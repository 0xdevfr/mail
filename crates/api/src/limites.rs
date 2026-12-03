use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use redis::Script;
use redis::aio::ConnectionManager;

use crate::erreur::ErreurApi;

const SCRIPT_FENETRE: &str = r#"
local maintenant = tonumber(ARGV[1])
local fenetre = tonumber(ARGV[2])
local max = tonumber(ARGV[3])
redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', maintenant - fenetre)
if redis.call('ZCARD', KEYS[1]) >= max then
  local ancien = redis.call('ZRANGE', KEYS[1], 0, 0, 'WITHSCORES')
  return math.max(1, math.ceil((tonumber(ancien[2]) + fenetre - maintenant) / 1000))
end
redis.call('ZADD', KEYS[1], maintenant, ARGV[4])
redis.call('PEXPIRE', KEYS[1], fenetre)
return 0
"#;

#[derive(Debug, Clone, Copy)]
pub struct ReglagesLimites {
    pub par_cle: u32,
    pub par_ip: u32,
    pub fenetre_secondes: u64,
    pub flux_par_compte: usize,
}

pub struct Limites {
    connexion: ConnectionManager,
    reglages: ReglagesLimites,
    flux: Arc<Mutex<HashMap<String, usize>>>,
}

pub struct JetonFlux {
    flux: Arc<Mutex<HashMap<String, usize>>>,
    cle: String,
}

impl Drop for JetonFlux {
    fn drop(&mut self) {
        if let Ok(mut table) = self.flux.lock()
            && let Some(n) = table.get_mut(&self.cle)
        {
            *n -= 1;
            if *n == 0 {
                table.remove(&self.cle);
            }
        }
    }
}

impl Limites {
    pub fn nouvelles(connexion: ConnectionManager, reglages: ReglagesLimites) -> Self {
        Self {
            connexion,
            reglages,
            flux: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn compter(&self, cle: &str, max: u32) -> Result<(), ErreurApi> {
        let attente: u64 = Script::new(SCRIPT_FENETRE)
            .key(format!("rl:{cle}"))
            .arg(buvard_core::stockage::en_ms(time::OffsetDateTime::now_utc()))
            .arg(self.reglages.fenetre_secondes * 1000)
            .arg(max)
            .arg(uuid::Uuid::new_v4().to_string())
            .invoke_async(&mut self.connexion.clone())
            .await?;
        if attente > 0 {
            return Err(ErreurApi::trop_de_requetes(attente));
        }
        Ok(())
    }

    pub async fn par_ip(&self, ip: &str) -> Result<(), ErreurApi> {
        self.compter(&format!("ip:{ip}"), self.reglages.par_ip)
            .await
    }

    pub async fn par_appelant(&self, cle: &str) -> Result<(), ErreurApi> {
        self.compter(cle, self.reglages.par_cle).await
    }

    pub fn ouvrir_flux(&self, cle: &str) -> Result<JetonFlux, ErreurApi> {
        let mut table = self
            .flux
            .lock()
            .map_err(|_| ErreurApi::interne("verrou des flux"))?;
        let n = table.entry(cle.to_string()).or_insert(0);
        if *n >= self.reglages.flux_par_compte {
            return Err(ErreurApi::trop_de_requetes(5));
        }
        *n += 1;
        Ok(JetonFlux {
            flux: Arc::clone(&self.flux),
            cle: cle.to_string(),
        })
    }
}
