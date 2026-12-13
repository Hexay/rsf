//! `returns`: stdin `{fn, side, rets}` lines → `fn\tside\t<evidence::Returns>` (tools/oracle/batch.py `verdicts`).

use std::io::BufRead;

#[derive(serde::Deserialize)]
struct Line {
    #[serde(rename = "fn")]
    f: String,
    side: String,
    rets: Vec<serde_json::Value>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in std::io::stdin().lock().lines() {
        let l: Line = serde_json::from_str(&line?)?;
        println!("{}\t{}\t{:?}", l.f, l.side, rsf_vectors::evidence::returns(&l.f, &l.rets));
    }
    Ok(())
}
