#![forbid(unsafe_code)]
//! BetterOffice spreadsheet formula engine and CSV exporter for SigmaOS.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SheetError {
    #[error("invalid cell reference: {0}")]
    InvalidRef(String),
    #[error("cyclic formula detected at {0}")]
    Cycle(String),
    #[error("invalid formula: {0}")]
    InvalidFormula(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Empty,
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub cells: BTreeMap<String, String>,
}

impl Sheet {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cells: BTreeMap::new(),
        }
    }

    pub fn set_cell(&mut self, cell_ref: &str, raw: impl Into<String>) -> Result<(), SheetError> {
        let norm = normalize_ref(cell_ref)?;
        self.cells.insert(norm, raw.into());
        Ok(())
    }

    pub fn eval_cell(&self, cell_ref: &str) -> Result<CellValue, SheetError> {
        let norm = normalize_ref(cell_ref)?;
        let mut visiting = Vec::new();
        self.eval_inner(&norm, &mut visiting)
    }

    fn eval_inner(&self, norm: &str, visiting: &mut Vec<String>) -> Result<CellValue, SheetError> {
        let Some(raw) = self.cells.get(norm) else {
            return Ok(CellValue::Empty);
        };
        let trimmed = raw.trim();
        if !trimmed.starts_with('=') {
            if let Ok(n) = trimmed.parse::<f64>() {
                return Ok(CellValue::Number(n));
            }
            return Ok(CellValue::Text(trimmed.to_string()));
        }
        if visiting.iter().any(|v| v == norm) {
            return Err(SheetError::Cycle(norm.to_string()));
        }
        visiting.push(norm.to_string());
        let expr = trimmed[1..].trim();
        let res = self.eval_formula(expr, visiting);
        visiting.pop();
        res
    }

    fn eval_formula(
        &self,
        expr: &str,
        visiting: &mut Vec<String>,
    ) -> Result<CellValue, SheetError> {
        let open = expr
            .find('(')
            .ok_or_else(|| SheetError::InvalidFormula(expr.to_string()))?;
        let close = expr
            .rfind(')')
            .ok_or_else(|| SheetError::InvalidFormula(expr.to_string()))?;
        let func = expr[..open].trim().to_ascii_uppercase();
        let arg = expr[open + 1..close].trim();
        let refs = expand_range(arg)?;
        let mut nums = Vec::new();
        for r in refs {
            if let CellValue::Number(n) = self.eval_inner(&r, visiting)? {
                nums.push(n);
            }
        }
        let val = match func.as_str() {
            "SUM" => nums.iter().sum(),
            "AVG" | "AVERAGE" => {
                if nums.is_empty() {
                    0.0
                } else {
                    nums.iter().sum::<f64>() / (nums.len() as f64)
                }
            }
            "MIN" => nums.iter().copied().reduce(f64::min).unwrap_or(0.0),
            "MAX" => nums.iter().copied().reduce(f64::max).unwrap_or(0.0),
            "COUNT" => nums.len() as f64,
            _ => return Err(SheetError::InvalidFormula(expr.to_string())),
        };
        Ok(CellValue::Number(val))
    }

    pub fn to_csv(&self, rows: usize, cols: usize) -> String {
        let mut out = String::new();
        for r in 1..=rows {
            let mut row_vals = Vec::with_capacity(cols);
            for c in 0..cols {
                let col_ch = (b'A' + (c as u8)) as char;
                let cell_ref = format!("{col_ch}{r}");
                let s = match self.eval_cell(&cell_ref).unwrap_or(CellValue::Empty) {
                    CellValue::Empty => String::new(),
                    CellValue::Number(n) => format!("{n}"),
                    CellValue::Text(t) => t,
                };
                row_vals.push(s);
            }
            out.push_str(&row_vals.join(","));
            out.push('\n');
        }
        out
    }
}

fn normalize_ref(r: &str) -> Result<String, SheetError> {
    let up = r.trim().to_ascii_uppercase();
    let split = up
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(|| SheetError::InvalidRef(r.to_string()))?;
    let (col, row) = up.split_at(split);
    if col.len() != 1
        || !col.chars().all(|c| c.is_ascii_alphabetic())
        || row.parse::<usize>().is_err()
    {
        return Err(SheetError::InvalidRef(r.to_string()));
    }
    Ok(up)
}

fn expand_range(arg: &str) -> Result<Vec<String>, SheetError> {
    if let Some((start, end)) = arg.split_once(':') {
        let s = normalize_ref(start)?;
        let e = normalize_ref(end)?;
        let c1 = s.as_bytes()[0];
        let c2 = e.as_bytes()[0];
        let r1: usize = s[1..].parse().unwrap();
        let r2: usize = e[1..].parse().unwrap();
        let mut out = Vec::new();
        for r in r1.min(r2)..=r1.max(r2) {
            for c in c1.min(c2)..=c1.max(c2) {
                out.push(format!("{}{}", c as char, r));
            }
        }
        Ok(out)
    } else {
        Ok(vec![normalize_ref(arg)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sheet_formulas_and_csv_aaa() {
        // Arrange
        let mut s = Sheet::new("Budget");
        s.set_cell("A1", "10").unwrap();
        s.set_cell("A2", "20").unwrap();
        s.set_cell("A3", "30").unwrap();
        s.set_cell("A4", "=SUM(A1:A3)").unwrap();
        s.set_cell("B1", "=AVG(A1:A3)").unwrap();

        // Act
        let sum = s.eval_cell("A4").unwrap();
        let avg = s.eval_cell("B1").unwrap();
        let csv = s.to_csv(4, 2);

        // Assert
        assert_eq!(sum, CellValue::Number(60.0));
        assert_eq!(avg, CellValue::Number(20.0));
        assert!(csv.contains("60,"));
    }

    #[test]
    fn test_invalid_ref_fails_fast_aaa() {
        // Arrange
        let mut s = Sheet::new("Err");

        // Act
        let res = s.set_cell("123", "5");

        // Assert
        assert_eq!(res, Err(SheetError::InvalidRef("123".into())));
    }
}
