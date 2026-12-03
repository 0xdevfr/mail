use std::fmt::Write;
use std::sync::atomic::{AtomicU64, Ordering};

const MOTIFS: [&str; 5] = ["domaine", "boite", "taille", "destinataires", "plein"];

#[derive(Default)]
pub struct Metriques {
    recus: AtomicU64,
    refus: [AtomicU64; 5],
    connexions_refusees: AtomicU64,
    sessions: AtomicU64,
}

impl Metriques {
    pub fn recu(&self) {
        self.recus.fetch_add(1, Ordering::Relaxed);
    }

    pub fn refus(&self, motif: &str) {
        if let Some(i) = MOTIFS.iter().position(|m| *m == motif) {
            self.refus[i].fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn connexion_refusee(&self) {
        self.connexions_refusees.fetch_add(1, Ordering::Relaxed);
    }

    pub fn session(&self) {
        self.sessions.fetch_add(1, Ordering::Relaxed);
    }

    pub fn refus_pour(&self, motif: &str) -> u64 {
        MOTIFS
            .iter()
            .position(|m| *m == motif)
            .map(|i| self.refus[i].load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    pub fn rendre(&self, octets_en_memoire: Option<u64>) -> String {
        let mut texte = String::new();
        let _ = writeln!(texte, "# TYPE buvard_smtp_mails_recus_total counter");
        let _ = writeln!(
            texte,
            "buvard_smtp_mails_recus_total {}",
            self.recus.load(Ordering::Relaxed)
        );
        let _ = writeln!(texte, "# TYPE buvard_smtp_refus_total counter");
        for (motif, compteur) in MOTIFS.iter().zip(&self.refus) {
            let _ = writeln!(
                texte,
                "buvard_smtp_refus_total{{motif=\"{motif}\"}} {}",
                compteur.load(Ordering::Relaxed)
            );
        }
        let _ = writeln!(texte, "# TYPE buvard_smtp_reponses_452_total counter");
        let _ = writeln!(
            texte,
            "buvard_smtp_reponses_452_total {}",
            self.refus_pour("plein") + self.refus_pour("destinataires")
        );
        let _ = writeln!(texte, "# TYPE buvard_smtp_sessions_total counter");
        let _ = writeln!(
            texte,
            "buvard_smtp_sessions_total {}",
            self.sessions.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            texte,
            "# TYPE buvard_smtp_connexions_refusees_total counter"
        );
        let _ = writeln!(
            texte,
            "buvard_smtp_connexions_refusees_total {}",
            self.connexions_refusees.load(Ordering::Relaxed)
        );
        if let Some(octets) = octets_en_memoire {
            let _ = writeln!(texte, "# TYPE buvard_octets_en_memoire gauge");
            let _ = writeln!(texte, "buvard_octets_en_memoire {octets}");
        }
        texte
    }
}
