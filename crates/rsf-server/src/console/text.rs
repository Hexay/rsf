//! Reply formatting shared by console commands: durations and `TextTable`.

/// port: NumberExtensions.FormatSecondsLong(long) — the unit steps are float divisions, floored.
#[crate::probe::hit]
pub fn format_seconds_long(s: i64) -> String {
    let minutes = (s as f32 / 60.0).floor();
    let hours = (minutes / 60.0).floor();
    let days = (hours / 24.0).floor();
    if s < 60 {
        format!("{s} seconds")
    } else if minutes < 60.0 {
        format!("{minutes} minutes")
    } else if hours < 48.0 {
        format!("{hours} hours")
    } else if days < 2.0 {
        format!("{} days, {} hours", days % 7.0, hours % 24.0)
    } else {
        format!("{days} days")
    }
}

/// port: TextTable (string cells, padded) — `ToString`: each cell padded to its column's widest
/// value plus one space, one line per row; a short row ends early.
#[derive(Debug, Default)]
pub struct TextTable {
    titles: Vec<String>,
    widths: Vec<usize>,
    rows: Vec<Vec<String>>,
}

impl TextTable {
    pub fn new(titles: &[&str]) -> Self {
        Self {
            titles: titles.iter().map(|t| (*t).to_owned()).collect(),
            widths: titles.iter().map(|t| t.chars().count()).collect(),
            rows: Vec::new(),
        }
    }

    pub fn add_row(&mut self, values: Vec<String>) {
        let mut values = values;
        values.truncate(self.titles.len());
        for (w, v) in self.widths.iter_mut().zip(&values) {
            *w = (*w).max(v.chars().count());
        }
        self.rows.push(values);
    }

    /// port: TextTable.ToJson — `[{title: value, …}]`, compact; cells of the `raw` columns are
    /// written unquoted (`stringify: false` numbers), the rest as JSON strings.
    #[crate::probe::hit]
    pub fn to_json(&self, raw: &[usize]) -> String {
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|r| {
                let cells: Vec<String> = r
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let v = if raw.contains(&i) { v.clone() } else { json_str(v) };
                        format!("{}:{v}", json_str(&self.titles[i]))
                    })
                    .collect();
                format!("{{{}}}", cells.join(","))
            })
            .collect();
        format!("[{}]", rows.join(","))
    }
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

impl std::fmt::Display for TextTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let line = |f: &mut std::fmt::Formatter<'_>, cells: &[String]| {
            for (c, w) in cells.iter().zip(&self.widths) {
                write!(f, "{c:<width$}", width = w + 1)?;
            }
            writeln!(f)
        };
        line(f, &self.titles)?;
        for r in &self.rows {
            line(f, r)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_like_vanilla() {
        assert_eq!(format_seconds_long(59), "59 seconds");
        assert_eq!(format_seconds_long(7200), "2 hours");
        assert_eq!(format_seconds_long(3599), "59 minutes");
        assert_eq!(format_seconds_long(47 * 3600), "47 hours");
        assert_eq!(format_seconds_long(49 * 3600), "2 days");
        assert_eq!(format_seconds_long(86_400 * 30), "30 days");
    }

    #[test]
    fn table_pads_each_column_to_its_widest_cell() {
        let mut t = TextTable::new(&["id", "name"]);
        t.add_row(vec!["1234".into(), "x".into()]);
        assert_eq!(t.to_string(), "id   name \n1234 x    \n");
    }
}
