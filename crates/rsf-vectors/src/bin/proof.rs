//! `proof`: stdin `{fn, side, passes}` lines → `fn\tside\t<evidence::Proof>\t<second outcome's tier>`
//! (tools/oracle/batch.py `verdicts`).

use std::io::BufRead;

use rsf_vectors::evidence::{Pass, Proof, proof};

#[derive(serde::Deserialize)]
struct Line {
    #[serde(rename = "fn")]
    f: String,
    side: String,
    passes: Vec<Pass>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in std::io::stdin().lock().lines() {
        let l: Line = serde_json::from_str(&line?)?;
        let (verdict, second) = match proof(&l.f, &l.passes) {
            Proof::Proven { second } => ("Proven".to_owned(), second.unwrap_or_default()),
            p => (format!("{p:?}"), String::new()),
        };
        println!("{}\t{}\t{verdict}\t{second}", l.f, l.side);
    }
    Ok(())
}
