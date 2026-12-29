//! What the search field understands besides names: sums and timers.

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Sum(String),
    /// Seconds
    Timer(u64),
}

pub fn answer(text: &str) -> Option<Answer> {
    timer(text).map(Answer::Timer).or_else(|| sum(text).map(Answer::Sum))
}

/// "timer 10", "5 min", "90 sec", "timer 1h 30m"
fn timer(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase();
    let (named, rest) = match text.strip_prefix("timer") {
        Some(rest) => (true, rest),
        None => (false, text.as_str()),
    };
    let (mut total, mut number, mut unit, mut units) = (0u64, String::new(), String::new(), 0);
    let mut close = |number: &mut String, unit: &mut String| -> Option<()> {
        if number.is_empty() && unit.is_empty() {
            return Some(());
        }
        let n: u64 = number.parse().ok().filter(|&n| n < 100_000)?;
        total += n * match unit.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "h" | "hour" | "hours" => 3600,
            "" if named => 60,
            _ => return None,
        };
        units += 1;
        number.clear();
        unit.clear();
        Some(())
    };
    for c in rest.chars() {
        if c.is_ascii_digit() {
            if !unit.is_empty() {
                close(&mut number, &mut unit)?;
            }
            number.push(c);
        } else if c.is_alphabetic() {
            unit.push(c);
        } else if c != ' ' {
            return None;
        }
    }
    close(&mut number, &mut unit)?;
    (units > 0 && total > 0 && total <= 24 * 3600).then_some(total)
}

/// A sum with + - * / % ^ and brackets. A single number is not a sum.
fn sum(text: &str) -> Option<String> {
    let clean: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && *c != ',').map(|c| match c { 'x' | '×' => '*', '÷' => '/', '−' => '-', c => c }).collect();
    if clean.len() > 100 || !clean.iter().any(|c| c.is_ascii_digit()) || !clean.iter().skip(1).any(|c| "+-*/^%".contains(*c)) {
        return None;
    }
    let mut p = Parser { text: &clean, at: 0 };
    let n = p.plus()?;
    (p.at == clean.len() && n.is_finite()).then(|| {
        let text = format!("{n:.8}");
        let text = text.trim_end_matches('0').trim_end_matches('.');
        if text == "-0" { "0".into() } else { text.into() }
    })
}

struct Parser<'a> {
    text: &'a [char],
    at: usize,
}

impl Parser<'_> {
    fn take(&mut self, any: &str) -> Option<char> {
        let c = *self.text.get(self.at).filter(|c| any.contains(**c))?;
        self.at += 1;
        Some(c)
    }

    fn plus(&mut self) -> Option<f64> {
        let mut n = self.times()?;
        while let Some(c) = self.take("+-") {
            let m = self.times()?;
            n = if c == '+' { n + m } else { n - m };
        }
        Some(n)
    }

    fn times(&mut self) -> Option<f64> {
        let mut n = self.power()?;
        while let Some(c) = self.take("*/") {
            let m = self.power()?;
            n = if c == '*' { n * m } else { n / m };
        }
        Some(n)
    }

    fn power(&mut self) -> Option<f64> {
        if self.take("-").is_some() {
            return Some(-self.power()?);
        }
        let mut n = self.one()?;
        while self.take("%").is_some() {
            n /= 100.0;
        }
        if self.take("^").is_some() { Some(n.powf(self.power()?)) } else { Some(n) }
    }

    fn one(&mut self) -> Option<f64> {
        if self.take("(").is_some() {
            let n = self.plus()?;
            self.take(")")?;
            return Some(n);
        }
        let from = self.at;
        while self.take("0123456789.").is_some() {}
        self.text[from..self.at].iter().collect::<String>().parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        for (text, is) in [("2+3*4", "14"), ("(2+3)*4", "20"), ("-2^2", "-4"), ("2^3^2", "512"), ("10/4", "2.5"), ("0.1+0.2", "0.3"), ("200*15%", "30"), ("1,200 x 3", "3600"), ("5--2", "7")] {
            assert_eq!(sum(text).as_deref(), Some(is), "{text}");
        }
        for text in ["", "5", "-5", "1/0", "2+", "(1+2", "7-zip", "c++", "1..2+1", "word"] {
            assert_eq!(sum(text), None, "{text}");
        }
        assert_eq!(sum(&format!("{}1+1", "(".repeat(99999))), None);
    }

    #[test]
    fn timers() {
        for (text, is) in [("timer 10", 600), ("5 min", 300), ("90 sec", 90), ("Timer 1h 30m", 5400), ("2h", 7200)] {
            assert_eq!(answer(text), Some(Answer::Timer(is)), "{text}");
        }
        for text in ["timer", "10", "7 zip", "m", "timer 99999999999999999999", "0 min", "1000h"] {
            assert_eq!(timer(text), None, "{text}");
        }
    }
}
