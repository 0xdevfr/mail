use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Clone)]
pub struct Connexions {
    global: Arc<Semaphore>,
    par_ip: Arc<Mutex<HashMap<IpAddr, usize>>>,
    max_par_ip: usize,
}

pub struct Jeton {
    _permis: OwnedSemaphorePermit,
    par_ip: Arc<Mutex<HashMap<IpAddr, usize>>>,
    ip: IpAddr,
}

impl Drop for Jeton {
    fn drop(&mut self) {
        if let Ok(mut table) = self.par_ip.lock()
            && let Some(compte) = table.get_mut(&self.ip)
        {
            *compte -= 1;
            if *compte == 0 {
                table.remove(&self.ip);
            }
        }
    }
}

impl Connexions {
    pub fn nouvelles(max: usize, max_par_ip: usize) -> Self {
        Self {
            global: Arc::new(Semaphore::new(max)),
            par_ip: Arc::new(Mutex::new(HashMap::new())),
            max_par_ip,
        }
    }

    pub fn prendre(&self, ip: IpAddr) -> Option<Jeton> {
        let mut table = self.par_ip.lock().ok()?;
        let compte = table.entry(ip).or_insert(0);
        if *compte >= self.max_par_ip {
            return None;
        }
        let permis = Arc::clone(&self.global).try_acquire_owned().ok()?;
        *compte += 1;
        Some(Jeton {
            _permis: permis,
            par_ip: Arc::clone(&self.par_ip),
            ip,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plafonne_par_ip_et_globalement() {
        let c = Connexions::nouvelles(3, 2);
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        let b: IpAddr = "10.0.0.2".parse().unwrap();
        let j1 = c.prendre(a).unwrap();
        let _j2 = c.prendre(a).unwrap();
        assert!(c.prendre(a).is_none());
        let _j3 = c.prendre(b).unwrap();
        assert!(c.prendre(b).is_none());
        drop(j1);
        assert!(c.prendre(a).is_some());
    }
}
