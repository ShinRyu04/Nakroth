use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NumericColumnStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub avg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabularDataset {
    pub delimiter: char,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

pub fn detect_delimiter(first_line: &str) -> char {
    let candidates = [',', ';', '\t', '|'];
    candidates
        .into_iter()
        .max_by_key(|&c| first_line.matches(c).count())
        .unwrap_or(',')
}

pub fn parse_delimited_table(raw: &str) -> TabularDataset {
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let Some(first) = lines.next() else {
        return TabularDataset {
            delimiter: ',',
            headers: Vec::new(),
            rows: Vec::new(),
        };
    };
    let delimiter = detect_delimiter(first);
    let split_line = |line: &str| -> Vec<String> {
        line.split(delimiter)
            .map(|c| c.trim().trim_matches('"').to_string())
            .collect()
    };
    let headers = split_line(first);
    let rows: Vec<Vec<String>> = lines.map(split_line).collect();
    TabularDataset {
        delimiter,
        headers,
        rows,
    }
}

impl TabularDataset {
    pub fn sort_by_column(&mut self, col_idx: usize, ascending: bool) {
        self.rows.sort_by(|a, b| {
            let va = a.get(col_idx).map(String::as_str).unwrap_or("");
            let vb = b.get(col_idx).map(String::as_str).unwrap_or("");
            let ord = match (va.parse::<f64>(), vb.parse::<f64>()) {
                (Ok(na), Ok(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
                _ => va.cmp(vb),
            };
            if ascending { ord } else { ord.reverse() }
        });
    }

    pub fn numeric_stats(&self, col_idx: usize) -> Option<NumericColumnStats> {
        let mut count = 0usize;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0;
        for r in &self.rows {
            if let Some(Ok(n)) = r.get(col_idx).map(|s| s.parse::<f64>()) {
                count += 1;
                min = min.min(n);
                max = max.max(n);
                sum += n;
            }
        }
        if count == 0 {
            None
        } else {
            Some(NumericColumnStats {
                count,
                min,
                max,
                sum,
                avg: sum / count as f64,
            })
        }
    }
}
