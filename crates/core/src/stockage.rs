use std::collections::HashMap;

use redis::Script;
use redis::aio::ConnectionManager;
use serde::Serialize;
use time::OffsetDateTime;

use crate::limites::{DUREE_VIE_SECONDES, MAILS_PAR_BOITE, PLAFOND_MEMOIRE_OCTETS};

pub const CLE_OCTETS: &str = "bytes:total";
pub const CLE_EXPIRATION: &str = "expiry";

const SCRIPT_ECRITURE: &str = r#"
local taille = tonumber(ARGV[6])
local total = tonumber(redis.call('GET', KEYS[3]) or '0')
if total + taille > tonumber(ARGV[10]) then
  return 0
end
redis.call('HSET', KEYS[1], 'eml', ARGV[2], 'expediteur', ARGV[3], 'sujet', ARGV[4], 'recu', ARGV[5], 'taille', ARGV[6], 'boite', ARGV[7])
redis.call('EXPIRE', KEYS[1], ARGV[8])
redis.call('ZADD', KEYS[2], ARGV[5], ARGV[1])
redis.call('EXPIRE', KEYS[2], ARGV[8])
redis.call('INCRBY', KEYS[3], taille)
redis.call('ZADD', KEYS[4], ARGV[11], ARGV[1] .. '|' .. ARGV[6] .. '|' .. ARGV[7])
local surplus = redis.call('ZCARD', KEYS[2]) - tonumber(ARGV[9])
if surplus > 0 then
  local anciens = redis.call('ZRANGE', KEYS[2], 0, surplus - 1)
  for _, ancien in ipairs(anciens) do
    local cle = 'msg:' .. ancien
    local t = redis.call('HGET', cle, 'taille')
    redis.call('DEL', cle)
    redis.call('ZREM', KEYS[2], ancien)
    if t and redis.call('ZREM', KEYS[4], ancien .. '|' .. t .. '|' .. ARGV[7]) == 1 then
      redis.call('DECRBY', KEYS[3], t)
    end
  end
end
redis.call('PUBLISH', KEYS[2], ARGV[1])
return 1
"#;

const SCRIPT_SUPPRESSION: &str = r#"
if redis.call('ZREM', KEYS[2], ARGV[1]) == 0 then
  return 0
end
local t = redis.call('HGET', KEYS[1], 'taille')
redis.call('DEL', KEYS[1])
if t and redis.call('ZREM', KEYS[4], ARGV[1] .. '|' .. t .. '|' .. ARGV[2]) == 1 then
  redis.call('DECRBY', KEYS[3], t)
end
return 1
"#;

const SCRIPT_PURGE: &str = r#"
local membres = redis.call('ZRANGEBYSCORE', KEYS[2], '-inf', ARGV[1], 'LIMIT', 0, 1000)
local liberes = 0
for _, m in ipairs(membres) do
  local id, t, boite = string.match(m, '^([^|]+)|(%d+)|(.*)$')
  redis.call('ZREM', KEYS[2], m)
  if id then
    redis.call('DEL', 'msg:' .. id)
    redis.call('ZREM', 'box:' .. boite, id)
    liberes = liberes + tonumber(t)
  end
end
if liberes > 0 then
  redis.call('DECRBY', KEYS[1], liberes)
end
if tonumber(redis.call('GET', KEYS[1]) or '0') < 0 then
  redis.call('SET', KEYS[1], 0)
end
return {#membres, liberes}
"#;

#[derive(Debug, thiserror::Error)]
pub enum ErreurStockage {
    #[error("redis : {0}")]
    Redis(#[from] redis::RedisError),
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Resume {
    pub id: String,
    pub expediteur: String,
    pub sujet: String,
    #[serde(with = "time::serde::rfc3339")]
    pub recu_le: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expire_le: OffsetDateTime,
    pub taille: u64,
}

pub struct Mail {
    pub resume: Resume,
    pub eml: Vec<u8>,
}

pub struct NouveauMail<'a> {
    pub boite: &'a str,
    pub eml: &'a [u8],
    pub expediteur: &'a str,
    pub sujet: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ecriture {
    Ecrit(String),
    Plein,
}

#[derive(Debug, Clone, Copy)]
pub struct Reglages {
    pub duree_vie_secondes: u64,
    pub mails_par_boite: usize,
    pub plafond_octets: u64,
}

impl Default for Reglages {
    fn default() -> Self {
        Self {
            duree_vie_secondes: DUREE_VIE_SECONDES,
            mails_par_boite: MAILS_PAR_BOITE,
            plafond_octets: PLAFOND_MEMOIRE_OCTETS,
        }
    }
}

#[derive(Clone)]
pub struct Stockage {
    connexion: ConnectionManager,
    reglages: Reglages,
}

pub fn cle_boite(boite: &str) -> String {
    format!("box:{boite}")
}

fn cle_mail(id: &str) -> String {
    format!("msg:{id}")
}

fn depuis_ms(ms: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

pub fn en_ms(date: OffsetDateTime) -> i64 {
    (date.unix_timestamp_nanos() / 1_000_000) as i64
}

impl Stockage {
    pub async fn connecter(url: &str, reglages: Reglages) -> Result<Self, ErreurStockage> {
        let client = redis::Client::open(url)?;
        let connexion = ConnectionManager::new(client).await?;
        Ok(Self {
            connexion,
            reglages,
        })
    }

    pub fn connexion(&self) -> ConnectionManager {
        self.connexion.clone()
    }

    pub async fn octets_en_memoire(&self) -> Result<u64, ErreurStockage> {
        let total: Option<i64> = redis::cmd("GET")
            .arg(CLE_OCTETS)
            .query_async(&mut self.connexion())
            .await?;
        Ok(total.unwrap_or(0).max(0) as u64)
    }

    pub async fn plein(&self) -> Result<bool, ErreurStockage> {
        Ok(self.octets_en_memoire().await? >= self.reglages.plafond_octets)
    }

    pub async fn ecrire(&self, mail: NouveauMail<'_>) -> Result<Ecriture, ErreurStockage> {
        let id = uuid::Uuid::now_v7().to_string();
        let recu = en_ms(OffsetDateTime::now_utc());
        let expire = recu + (self.reglages.duree_vie_secondes as i64) * 1000;
        let resultat: i64 = Script::new(SCRIPT_ECRITURE)
            .key(cle_mail(&id))
            .key(cle_boite(mail.boite))
            .key(CLE_OCTETS)
            .key(CLE_EXPIRATION)
            .arg(&id)
            .arg(mail.eml)
            .arg(mail.expediteur)
            .arg(mail.sujet)
            .arg(recu)
            .arg(mail.eml.len())
            .arg(mail.boite)
            .arg(self.reglages.duree_vie_secondes)
            .arg(self.reglages.mails_par_boite)
            .arg(self.reglages.plafond_octets)
            .arg(expire)
            .invoke_async(&mut self.connexion())
            .await?;
        Ok(if resultat == 1 {
            Ecriture::Ecrit(id)
        } else {
            Ecriture::Plein
        })
    }

    fn resume(&self, id: &str, champs: &HashMap<String, Vec<u8>>) -> Option<Resume> {
        let texte = |nom: &str| {
            champs
                .get(nom)
                .map(|v| String::from_utf8_lossy(v).into_owned())
        };
        let recu: i64 = texte("recu")?.parse().ok()?;
        Some(Resume {
            id: id.to_string(),
            expediteur: texte("expediteur").unwrap_or_default(),
            sujet: texte("sujet").unwrap_or_default(),
            recu_le: depuis_ms(recu),
            expire_le: depuis_ms(recu + (self.reglages.duree_vie_secondes as i64) * 1000),
            taille: texte("taille")?.parse().ok()?,
        })
    }

    pub async fn lister(&self, boite: &str) -> Result<Vec<Resume>, ErreurStockage> {
        let mut connexion = self.connexion();
        let ids: Vec<String> = redis::cmd("ZRANGE")
            .arg(cle_boite(boite))
            .arg(0)
            .arg(-1)
            .arg("REV")
            .query_async(&mut connexion)
            .await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut pipeline = redis::pipe();
        for id in &ids {
            pipeline
                .cmd("HMGET")
                .arg(cle_mail(id))
                .arg("expediteur")
                .arg("sujet")
                .arg("recu")
                .arg("taille")
                .arg("boite");
        }
        let lignes: Vec<Vec<Option<Vec<u8>>>> = pipeline.query_async(&mut connexion).await?;
        let noms = ["expediteur", "sujet", "recu", "taille", "boite"];
        Ok(ids
            .iter()
            .zip(lignes)
            .filter_map(|(id, valeurs)| {
                let champs: HashMap<String, Vec<u8>> = noms
                    .iter()
                    .zip(valeurs)
                    .filter_map(|(n, v)| v.map(|v| (n.to_string(), v)))
                    .collect();
                if champs.get("boite").map(Vec::as_slice) != Some(boite.as_bytes()) {
                    return None;
                }
                self.resume(id, &champs)
            })
            .collect())
    }

    pub async fn lister_apres(
        &self,
        boite: &str,
        apres: Option<&str>,
    ) -> Result<Vec<Resume>, ErreurStockage> {
        let tous = self.lister(boite).await?;
        Ok(match apres {
            Some(apres) => tous.into_iter().filter(|r| r.id.as_str() > apres).collect(),
            None => Vec::new(),
        })
    }

    pub async fn lire(&self, boite: &str, id: &str) -> Result<Option<Mail>, ErreurStockage> {
        let champs: HashMap<String, Vec<u8>> = redis::cmd("HGETALL")
            .arg(cle_mail(id))
            .query_async(&mut self.connexion())
            .await?;
        if champs.get("boite").map(Vec::as_slice) != Some(boite.as_bytes()) {
            return Ok(None);
        }
        let Some(resume) = self.resume(id, &champs) else {
            return Ok(None);
        };
        let eml = champs.get("eml").cloned().unwrap_or_default();
        Ok(Some(Mail { resume, eml }))
    }

    pub async fn supprimer(&self, boite: &str, id: &str) -> Result<bool, ErreurStockage> {
        let resultat: i64 = Script::new(SCRIPT_SUPPRESSION)
            .key(cle_mail(id))
            .key(cle_boite(boite))
            .key(CLE_OCTETS)
            .key(CLE_EXPIRATION)
            .arg(id)
            .arg(boite)
            .invoke_async(&mut self.connexion())
            .await?;
        Ok(resultat == 1)
    }

    pub async fn purger(&self) -> Result<Purge, ErreurStockage> {
        self.purger_jusqua(OffsetDateTime::now_utc()).await
    }

    pub async fn purger_jusqua(&self, maintenant: OffsetDateTime) -> Result<Purge, ErreurStockage> {
        let script = Script::new(SCRIPT_PURGE);
        let mut purge = Purge::default();
        loop {
            let (mails, octets): (u64, u64) = script
                .key(CLE_OCTETS)
                .key(CLE_EXPIRATION)
                .arg(en_ms(maintenant))
                .invoke_async(&mut self.connexion())
                .await?;
            purge.mails += mails;
            purge.octets += octets;
            if mails < 1000 {
                return Ok(purge);
            }
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Purge {
    pub mails: u64,
    pub octets: u64,
}
