use std::future::Future;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use buvard_core::analyse::{self, EnTete};
use buvard_core::boite::{RefusAdresse, boite_depuis_adresse};
use buvard_core::limites::{DESTINATAIRES_MAX, TAILLE_MAX_MAIL};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio_rustls::TlsAcceptor;

use crate::metriques::Metriques;

pub trait Flux: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Flux for T {}

#[derive(Debug, PartialEq, Eq)]
pub enum Depot {
    Accepte,
    Plein,
}

pub trait Depots: Send + Sync + 'static {
    fn plein(&self) -> impl Future<Output = anyhow::Result<bool>> + Send;
    fn deposer(
        &self,
        boite: &str,
        eml: &[u8],
        en_tete: &EnTete,
    ) -> impl Future<Output = anyhow::Result<Depot>> + Send;
}

pub struct Reglages {
    pub domaine: String,
    pub nom_hote: String,
    pub delai_commande: Duration,
    pub tls: Option<TlsAcceptor>,
}

#[derive(Debug, Default)]
pub struct Bilan {
    pub helo: String,
    pub destinataires: Vec<String>,
    pub octets: usize,
    pub mails: u32,
    pub dernier_code: u16,
    pub tls: bool,
}

const LONGUEUR_MAX_COMMANDE: usize = 2048;
const LONGUEUR_MAX_LIGNE_DONNEES: usize = 64 * 1024;
const ERREURS_MAX: u32 = 10;

enum Ligne {
    Complete(Vec<u8>),
    TropLongue,
    Fin,
}

async fn lire_ligne<L: AsyncBufReadExt + Unpin>(
    lecteur: &mut L,
    max: usize,
) -> std::io::Result<Ligne> {
    let mut ligne = Vec::new();
    let mut trop_longue = false;
    loop {
        let tampon = lecteur.fill_buf().await?;
        if tampon.is_empty() {
            return Ok(Ligne::Fin);
        }
        let (morceau, fini) = match tampon.iter().position(|&c| c == b'\n') {
            Some(i) => (&tampon[..=i], true),
            None => (tampon, false),
        };
        let longueur = morceau.len();
        if !trop_longue && ligne.len() + longueur <= max {
            ligne.extend_from_slice(morceau);
        } else {
            trop_longue = true;
            ligne.clear();
        }
        lecteur.consume(longueur);
        if fini {
            return Ok(if trop_longue {
                Ligne::TropLongue
            } else {
                Ligne::Complete(ligne)
            });
        }
    }
}

fn adresse_entre_chevrons(argument: &str) -> Option<(&str, &str)> {
    let debut = argument.find('<')?;
    let fin = argument[debut..].find('>')? + debut;
    Some((argument[debut + 1..fin].trim(), argument[fin + 1..].trim()))
}

fn sans_route(adresse: &str) -> &str {
    match adresse.split_once(':') {
        Some((route, reste)) if route.starts_with('@') => reste,
        _ => adresse,
    }
}

fn taille_annoncee(parametres: &str) -> Option<usize> {
    parametres.split_ascii_whitespace().find_map(|p| {
        let (cle, valeur) = p.split_once('=')?;
        cle.eq_ignore_ascii_case("SIZE")
            .then(|| valeur.parse().ok())
            .flatten()
    })
}

struct Session<'a, D: Depots> {
    lecteur: BufReader<Box<dyn Flux>>,
    reglages: &'a Reglages,
    depots: &'a D,
    metriques: &'a Metriques,
    ip: IpAddr,
    id: String,
    expediteur: Option<String>,
    boites: Vec<String>,
    bilan: Bilan,
    erreurs: u32,
}

impl<D: Depots> Session<'_, D> {
    async fn repondre(&mut self, code: u16, texte: &str) -> std::io::Result<()> {
        self.bilan.dernier_code = code;
        if code >= 500 {
            self.erreurs += 1;
        }
        let ligne = format!("{code} {texte}\r\n");
        let flux = self.lecteur.get_mut();
        flux.write_all(ligne.as_bytes()).await?;
        flux.flush().await
    }

    async fn repondre_multi(&mut self, code: u16, lignes: &[String]) -> std::io::Result<()> {
        self.bilan.dernier_code = code;
        let mut texte = String::new();
        for (i, l) in lignes.iter().enumerate() {
            let sep = if i + 1 == lignes.len() { ' ' } else { '-' };
            texte.push_str(&format!("{code}{sep}{l}\r\n"));
        }
        let flux = self.lecteur.get_mut();
        flux.write_all(texte.as_bytes()).await?;
        flux.flush().await
    }

    fn reinitialiser(&mut self) {
        self.expediteur = None;
        self.boites.clear();
    }

    async fn lire(&mut self, max: usize) -> std::io::Result<Ligne> {
        match tokio::time::timeout(
            self.reglages.delai_commande,
            lire_ligne(&mut self.lecteur, max),
        )
        .await
        {
            Ok(resultat) => resultat,
            Err(_) => Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "délai dépassé",
            )),
        }
    }

    async fn ehlo(&mut self, argument: &str, etendu: bool) -> std::io::Result<()> {
        if argument.is_empty() {
            return self.repondre(501, "5.5.4 Nom d'hôte attendu").await;
        }
        self.bilan.helo = argument.chars().take(255).collect();
        self.reinitialiser();
        if !etendu {
            let nom = self.reglages.nom_hote.clone();
            return self.repondre(250, &nom).await;
        }
        let mut lignes = vec![
            self.reglages.nom_hote.clone(),
            "PIPELINING".into(),
            format!("SIZE {TAILLE_MAX_MAIL}"),
            "8BITMIME".into(),
            "ENHANCEDSTATUSCODES".into(),
        ];
        if self.reglages.tls.is_some() && !self.bilan.tls {
            lignes.push("STARTTLS".into());
        }
        self.repondre_multi(250, &lignes).await
    }

    async fn mail_from(&mut self, argument: &str) -> std::io::Result<()> {
        if self.bilan.helo.is_empty() {
            return self.repondre(503, "5.5.1 EHLO d'abord").await;
        }
        if self.expediteur.is_some() {
            return self.repondre(503, "5.5.1 Transaction déjà ouverte").await;
        }
        let Some(reste) = argument
            .get(..5)
            .filter(|d| d.eq_ignore_ascii_case("FROM:"))
            .map(|_| &argument[5..])
        else {
            return self
                .repondre(501, "5.5.4 Syntaxe : MAIL FROM:<adresse>")
                .await;
        };
        let Some((adresse, parametres)) = adresse_entre_chevrons(reste) else {
            return self
                .repondre(501, "5.5.4 Syntaxe : MAIL FROM:<adresse>")
                .await;
        };
        if taille_annoncee(parametres).is_some_and(|t| t > TAILLE_MAX_MAIL) {
            self.metriques.refus("taille");
            return self
                .repondre(552, "5.3.4 Mail trop gros (1 Mo maximum)")
                .await;
        }
        self.expediteur = Some(sans_route(adresse).to_string());
        self.repondre(250, "2.1.0 Ok").await
    }

    async fn rcpt_to(&mut self, argument: &str) -> std::io::Result<()> {
        if self.expediteur.is_none() {
            return self.repondre(503, "5.5.1 MAIL FROM d'abord").await;
        }
        let Some(reste) = argument
            .get(..3)
            .filter(|d| d.eq_ignore_ascii_case("TO:"))
            .map(|_| &argument[3..])
        else {
            return self
                .repondre(501, "5.5.4 Syntaxe : RCPT TO:<adresse>")
                .await;
        };
        let Some((adresse, _)) = adresse_entre_chevrons(reste) else {
            return self
                .repondre(501, "5.5.4 Syntaxe : RCPT TO:<adresse>")
                .await;
        };
        let adresse = sans_route(adresse);
        let boite = match boite_depuis_adresse(adresse, &self.reglages.domaine) {
            Ok(boite) => boite,
            Err(RefusAdresse::DomaineEtranger) => {
                self.metriques.refus("domaine");
                return self.repondre(550, "5.7.1 Relais refusé").await;
            }
            Err(RefusAdresse::BoiteInvalide) => {
                self.metriques.refus("boite");
                return self.repondre(550, "5.1.1 Boîte invalide").await;
            }
        };
        if self.boites.contains(&boite) {
            return self.repondre(250, "2.1.5 Ok").await;
        }
        if self.boites.len() >= DESTINATAIRES_MAX {
            self.metriques.refus("destinataires");
            return self.repondre(452, "4.5.3 Trop de destinataires").await;
        }
        match self.depots.plein().await {
            Ok(false) => {}
            Ok(true) => {
                self.metriques.refus("plein");
                return self
                    .repondre(452, "4.3.1 Stockage plein, réessayez plus tard")
                    .await;
            }
            Err(erreur) => {
                tracing::error!(%erreur, "lecture du plafond mémoire");
                return self.repondre(451, "4.3.0 Erreur temporaire").await;
            }
        }
        self.bilan.destinataires.push(adresse.to_string());
        self.boites.push(boite);
        self.repondre(250, "2.1.5 Ok").await
    }

    fn en_tete_received(&self) -> String {
        let protocole = if self.bilan.tls { "ESMTPS" } else { "ESMTP" };
        let helo: String = self
            .bilan
            .helo
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .collect();
        format!(
            "Received: from {helo} ([{ip}])\r\n\tby {hote} (Buvard) with {protocole} id {id};\r\n\t{date}\r\n",
            ip = self.ip,
            hote = self.reglages.nom_hote,
            id = self.id,
            date = time::OffsetDateTime::now_utc()
                .format(&time::format_description::well_known::Rfc2822)
                .unwrap_or_default(),
        )
    }

    async fn data(&mut self) -> std::io::Result<bool> {
        if self.expediteur.is_none() {
            return self
                .repondre(503, "5.5.1 MAIL FROM d'abord")
                .await
                .map(|_| true);
        }
        if self.boites.is_empty() {
            return self
                .repondre(554, "5.5.1 Aucun destinataire valide")
                .await
                .map(|_| true);
        }
        self.repondre(354, "Terminez par <CRLF>.<CRLF>").await?;
        let mut corps = self.en_tete_received().into_bytes();
        let entete_len = corps.len();
        let mut trop_gros = false;
        loop {
            let ligne = match self.lire(LONGUEUR_MAX_LIGNE_DONNEES).await? {
                Ligne::Fin => return Ok(false),
                Ligne::TropLongue => {
                    trop_gros = true;
                    continue;
                }
                Ligne::Complete(ligne) => ligne,
            };
            if ligne == b".\r\n" || ligne == b".\n" {
                break;
            }
            if trop_gros {
                continue;
            }
            let contenu = ligne.strip_prefix(b".").unwrap_or(&ligne);
            if corps.len() - entete_len + contenu.len() > TAILLE_MAX_MAIL {
                trop_gros = true;
                continue;
            }
            corps.extend_from_slice(contenu);
        }
        if trop_gros {
            self.metriques.refus("taille");
            self.reinitialiser();
            self.repondre(552, "5.3.4 Mail trop gros (1 Mo maximum)")
                .await?;
            return Ok(true);
        }
        let en_tete = analyse::en_tete(&corps[entete_len..]);
        let boites = std::mem::take(&mut self.boites);
        let mut plein = false;
        let mut echec = false;
        for boite in &boites {
            match self.depots.deposer(boite, &corps, &en_tete).await {
                Ok(Depot::Accepte) => self.bilan.mails += 1,
                Ok(Depot::Plein) => plein = true,
                Err(erreur) => {
                    tracing::error!(%erreur, "écriture du mail");
                    echec = true;
                }
            }
        }
        self.reinitialiser();
        self.bilan.octets += corps.len();
        if echec {
            self.repondre(451, "4.3.0 Erreur temporaire").await?;
        } else if plein {
            self.metriques.refus("plein");
            self.repondre(452, "4.3.1 Stockage plein, réessayez plus tard")
                .await?;
        } else {
            self.metriques.recu();
            self.repondre(250, "2.0.0 Ok").await?;
        }
        Ok(true)
    }

    async fn starttls(&mut self) -> std::io::Result<bool> {
        let Some(accepteur) = self.reglages.tls.clone() else {
            self.repondre(502, "5.5.1 STARTTLS indisponible").await?;
            return Ok(true);
        };
        if self.bilan.tls {
            self.repondre(503, "5.5.1 TLS déjà actif").await?;
            return Ok(true);
        }
        self.repondre(220, "2.0.0 Prêt pour TLS").await?;
        let lecteur = std::mem::replace(
            &mut self.lecteur,
            BufReader::new(
                Box::new(tokio::io::join(tokio::io::empty(), tokio::io::sink())) as Box<dyn Flux>,
            ),
        );
        let flux = lecteur.into_inner();
        let chiffre = match tokio::time::timeout(
            self.reglages.delai_commande,
            accepteur.accept(flux),
        )
        .await
        {
            Ok(Ok(chiffre)) => chiffre,
            _ => return Ok(false),
        };
        self.lecteur = BufReader::new(Box::new(chiffre));
        self.bilan.tls = true;
        self.bilan.helo.clear();
        self.reinitialiser();
        Ok(true)
    }

    async fn boucle(&mut self) -> std::io::Result<()> {
        let accueil = format!("{} ESMTP Buvard", self.reglages.nom_hote);
        self.repondre(220, &accueil).await?;
        loop {
            if self.erreurs >= ERREURS_MAX {
                return self.repondre(421, "4.7.0 Trop d'erreurs").await;
            }
            let ligne = match self.lire(LONGUEUR_MAX_COMMANDE).await? {
                Ligne::Fin => return Ok(()),
                Ligne::TropLongue => {
                    self.repondre(500, "5.5.6 Ligne trop longue").await?;
                    continue;
                }
                Ligne::Complete(ligne) => ligne,
            };
            let ligne = String::from_utf8_lossy(&ligne);
            let ligne = ligne.trim_end_matches(['\r', '\n']);
            let (verbe, argument) = ligne.split_once(' ').unwrap_or((ligne, ""));
            let argument = argument.trim();
            match verbe.to_ascii_uppercase().as_str() {
                "EHLO" => self.ehlo(argument, true).await?,
                "HELO" => self.ehlo(argument, false).await?,
                "MAIL" => self.mail_from(argument).await?,
                "RCPT" => self.rcpt_to(argument).await?,
                "DATA" => {
                    if !self.data().await? {
                        return Ok(());
                    }
                }
                "RSET" => {
                    self.reinitialiser();
                    self.repondre(250, "2.0.0 Ok").await?
                }
                "NOOP" => self.repondre(250, "2.0.0 Ok").await?,
                "VRFY" => self.repondre(252, "2.5.0 Non vérifié").await?,
                "STARTTLS" => {
                    if !self.starttls().await? {
                        return Ok(());
                    }
                }
                "QUIT" => return self.repondre(221, "2.0.0 Au revoir").await,
                "AUTH" => self.repondre(502, "5.5.1 Aucune authentification").await?,
                _ => self.repondre(500, "5.5.2 Commande inconnue").await?,
            }
        }
    }
}

pub async fn servir<D: Depots>(
    flux: Box<dyn Flux>,
    ip: IpAddr,
    reglages: Arc<Reglages>,
    depots: Arc<D>,
    metriques: Arc<Metriques>,
    duree_max: Duration,
) -> Bilan {
    let mut session = Session {
        lecteur: BufReader::new(flux),
        reglages: &reglages,
        depots: depots.as_ref(),
        metriques: metriques.as_ref(),
        ip,
        id: uuid::Uuid::now_v7().simple().to_string(),
        expediteur: None,
        boites: Vec::new(),
        bilan: Bilan::default(),
        erreurs: 0,
    };
    match tokio::time::timeout(duree_max, session.boucle()).await {
        Ok(Ok(())) => {}
        Ok(Err(erreur)) => tracing::debug!(%erreur, "session interrompue"),
        Err(_) => {
            let _ = session.repondre(421, "4.4.2 Session trop longue").await;
        }
    }
    let _ = session.lecteur.get_mut().shutdown().await;
    session.bilan
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use tokio::io::{AsyncReadExt, DuplexStream};

    use super::*;

    #[derive(Default)]
    struct DepotsFactices {
        plein: AtomicBool,
        recus: Mutex<Vec<(String, Vec<u8>, EnTete)>>,
    }

    impl Depots for DepotsFactices {
        async fn plein(&self) -> anyhow::Result<bool> {
            Ok(self.plein.load(Ordering::Relaxed))
        }

        async fn deposer(
            &self,
            boite: &str,
            eml: &[u8],
            en_tete: &EnTete,
        ) -> anyhow::Result<Depot> {
            self.recus
                .lock()
                .unwrap()
                .push((boite.into(), eml.into(), en_tete.clone()));
            Ok(Depot::Accepte)
        }
    }

    fn reglages() -> Arc<Reglages> {
        Arc::new(Reglages {
            domaine: "in.exemple.fr".into(),
            nom_hote: "mx.in.exemple.fr".into(),
            delai_commande: Duration::from_secs(2),
            tls: None,
        })
    }

    async fn dialogue(depots: Arc<DepotsFactices>, entree: Vec<u8>) -> (String, Bilan) {
        let (client, serveur): (DuplexStream, DuplexStream) = tokio::io::duplex(4 * 1024 * 1024);
        let tache = tokio::spawn(servir(
            Box::new(serveur),
            "203.0.113.7".parse().unwrap(),
            reglages(),
            depots,
            Arc::new(Metriques::default()),
            Duration::from_secs(10),
        ));
        let (mut lecture, mut ecriture) = tokio::io::split(client);
        let envoi = tokio::spawn(async move {
            ecriture.write_all(&entree).await.unwrap();
            ecriture
        });
        let mut sortie = String::new();
        lecture.read_to_string(&mut sortie).await.unwrap();
        let _ = envoi.await;
        (sortie, tache.await.unwrap())
    }

    fn codes(sortie: &str) -> Vec<&str> {
        sortie
            .lines()
            .filter(|l| l.as_bytes().get(3) == Some(&b' '))
            .map(|l| &l[..3])
            .collect()
    }

    #[tokio::test]
    async fn recoit_un_mail_en_pipelining() {
        let depots = Arc::new(DepotsFactices::default());
        let entree = b"EHLO client.exemple\r\nMAIL FROM:<a@b.fr> SIZE=100\r\nRCPT TO:<Toto+x@IN.exemple.fr>\r\nRCPT TO:<toto@in.exemple.fr>\r\nRCPT TO:<titi@in.exemple.fr>\r\nDATA\r\nFrom: A <a@b.fr>\r\nSubject: Salut\r\n\r\n..point\r\n.\r\nQUIT\r\n".to_vec();
        let (sortie, bilan) = dialogue(Arc::clone(&depots), entree).await;
        assert_eq!(
            codes(&sortie),
            [
                "220", "250", "250", "250", "250", "250", "354", "250", "221"
            ]
        );
        assert!(sortie.contains("250-PIPELINING"));
        assert!(sortie.contains("250-SIZE 1048576"));
        assert!(!sortie.contains("STARTTLS"));
        let recus = depots.recus.lock().unwrap();
        assert_eq!(recus.len(), 2);
        assert_eq!(recus[0].0, "toto");
        assert_eq!(recus[1].0, "titi");
        let eml = String::from_utf8(recus[0].1.clone()).unwrap();
        assert!(eml.starts_with("Received: from client.exemple ([203.0.113.7])"));
        assert!(eml.ends_with("\r\n.point\r\n"));
        assert_eq!(recus[0].2.sujet, "Salut");
        assert_eq!(bilan.mails, 2);
    }

    #[tokio::test]
    async fn refuse_relais_et_boite_invalide() {
        let depots = Arc::new(DepotsFactices::default());
        let entree = b"HELO x\r\nMAIL FROM:<>\r\nRCPT TO:<victime@gmail.com>\r\nRCPT TO:<a b@in.exemple.fr>\r\nRCPT TO:<\xc3\xa9@in.exemple.fr>\r\nDATA\r\nQUIT\r\n".to_vec();
        let (sortie, _) = dialogue(Arc::clone(&depots), entree).await;
        assert_eq!(
            codes(&sortie),
            ["220", "250", "250", "550", "550", "550", "554", "221"]
        );
        assert!(depots.recus.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn refuse_taille_annoncee_et_reelle() {
        let depots = Arc::new(DepotsFactices::default());
        let mut entree = b"EHLO x\r\nMAIL FROM:<a@b.fr> SIZE=2000000\r\nMAIL FROM:<a@b.fr>\r\nRCPT TO:<t@in.exemple.fr>\r\nDATA\r\n".to_vec();
        let ligne = format!("{}\r\n", "x".repeat(998));
        for _ in 0..1100 {
            entree.extend_from_slice(ligne.as_bytes());
        }
        entree.extend_from_slice(b".\r\nQUIT\r\n");
        let (sortie, _) = dialogue(Arc::clone(&depots), entree).await;
        assert_eq!(
            codes(&sortie),
            ["220", "250", "552", "250", "250", "354", "552", "221"]
        );
        assert!(depots.recus.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn limite_les_destinataires_et_le_plafond() {
        let depots = Arc::new(DepotsFactices::default());
        let mut entree = b"EHLO x\r\nMAIL FROM:<a@b.fr>\r\n".to_vec();
        for i in 0..11 {
            entree.extend_from_slice(format!("RCPT TO:<b{i}@in.exemple.fr>\r\n").as_bytes());
        }
        entree.extend_from_slice(b"QUIT\r\n");
        let (sortie, _) = dialogue(Arc::clone(&depots), entree).await;
        let c = codes(&sortie);
        assert_eq!(c[c.len() - 2], "452");
        assert_eq!(c.iter().filter(|c| **c == "250").count(), 12);

        let plein = Arc::new(DepotsFactices::default());
        plein.plein.store(true, Ordering::Relaxed);
        let entree =
            b"EHLO x\r\nMAIL FROM:<a@b.fr>\r\nRCPT TO:<t@in.exemple.fr>\r\nQUIT\r\n".to_vec();
        let (sortie, _) = dialogue(plein, entree).await;
        assert_eq!(codes(&sortie), ["220", "250", "250", "452", "221"]);
    }

    #[tokio::test]
    async fn ordre_des_commandes_et_auth() {
        let depots = Arc::new(DepotsFactices::default());
        let entree = b"MAIL FROM:<a@b.fr>\r\nEHLO x\r\nRCPT TO:<t@in.exemple.fr>\r\nAUTH PLAIN abc\r\nSTARTTLS\r\nFOO\r\nQUIT\r\n".to_vec();
        let (sortie, _) = dialogue(depots, entree).await;
        assert_eq!(
            codes(&sortie),
            ["220", "503", "250", "503", "502", "502", "500", "221"]
        );
    }

    #[tokio::test]
    async fn coupe_apres_trop_d_erreurs() {
        let depots = Arc::new(DepotsFactices::default());
        let entree = b"X\r\n".repeat(20);
        let (sortie, _) = dialogue(depots, entree).await;
        assert!(sortie.trim_end().ends_with("421 4.7.0 Trop d'erreurs"));
    }

    #[test]
    fn analyse_les_parametres() {
        assert_eq!(taille_annoncee("SIZE=12 BODY=8BITMIME"), Some(12));
        assert_eq!(taille_annoncee("BODY=8BITMIME"), None);
        assert_eq!(sans_route("@relais.fr:t@in.exemple.fr"), "t@in.exemple.fr");
        assert_eq!(
            adresse_entre_chevrons(" <a@b> SIZE=1"),
            Some(("a@b", "SIZE=1"))
        );
    }
}
