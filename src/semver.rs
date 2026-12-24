use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    pub fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version { major, minor, patch, pre: None }
    }

    pub fn parse(text: &str) -> Result<Version, String> {
        let text = text.trim();
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre.to_string())),
            None => (text, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("`{text}` is not a version like 1.2.3"));
        }
        let number = |part: &str| part.parse::<u64>().map_err(|_| format!("`{text}` is not a version like 1.2.3"));
        Ok(Version { major: number(parts[0])?, minor: number(parts[1])?, patch: number(parts[2])?, pre })
    }

    fn core(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }
}

fn compare_pre(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Version) -> Ordering {
        self.core().cmp(&other.core()).then_with(|| match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => compare_pre(a, b),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Eq,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Predicate {
    op: Op,
    version: Version,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Req {
    text: String,
    predicates: Vec<Predicate>,
}

fn partial(text: &str) -> Result<(u64, Option<u64>, Option<u64>, Option<String>), String> {
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre.to_string())),
        None => (text, None),
    };
    let mut numbers = Vec::new();
    for part in core.split('.') {
        if matches!(part, "*" | "x" | "X") {
            break;
        }
        numbers.push(part.parse::<u64>().map_err(|_| format!("`{text}` is not a version requirement"))?);
    }
    if numbers.is_empty() || numbers.len() > 3 {
        return Err(format!("`{text}` is not a version requirement"));
    }
    Ok((numbers[0], numbers.get(1).copied(), numbers.get(2).copied(), pre))
}

fn push(predicates: &mut Vec<Predicate>, op: Op, major: u64, minor: u64, patch: u64) {
    predicates.push(Predicate { op, version: Version::new(major, minor, patch) });
}

fn parse_clause(clause: &str, predicates: &mut Vec<Predicate>) -> Result<(), String> {
    let clause = clause.trim();
    if clause.is_empty() || clause == "*" {
        return Ok(());
    }
    let (op, rest) = if let Some(rest) = clause.strip_prefix(">=") {
        (Some(Op::Ge), rest)
    } else if let Some(rest) = clause.strip_prefix("<=") {
        (Some(Op::Le), rest)
    } else if let Some(rest) = clause.strip_prefix('>') {
        (Some(Op::Gt), rest)
    } else if let Some(rest) = clause.strip_prefix('<') {
        (Some(Op::Lt), rest)
    } else if let Some(rest) = clause.strip_prefix('=') {
        (Some(Op::Eq), rest)
    } else {
        (None, clause)
    };
    let rest = rest.trim();
    if let Some(op) = op {
        let (major, minor, patch, pre) = partial(rest)?;
        let mut version = Version::new(major, minor.unwrap_or(0), patch.unwrap_or(0));
        version.pre = pre;
        match (op, minor, patch) {
            (Op::Eq, Some(_), Some(_)) => predicates.push(Predicate { op, version }),
            (Op::Eq, Some(minor), None) => {
                push(predicates, Op::Ge, major, minor, 0);
                push(predicates, Op::Lt, major, minor + 1, 0);
            }
            (Op::Eq, None, _) => {
                push(predicates, Op::Ge, major, 0, 0);
                push(predicates, Op::Lt, major + 1, 0, 0);
            }
            _ => predicates.push(Predicate { op, version }),
        }
        return Ok(());
    }
    if let Some(rest) = rest.strip_prefix('~') {
        let (major, minor, patch, _) = partial(rest.trim())?;
        push(predicates, Op::Ge, major, minor.unwrap_or(0), patch.unwrap_or(0));
        match minor {
            Some(minor) => push(predicates, Op::Lt, major, minor + 1, 0),
            None => push(predicates, Op::Lt, major + 1, 0, 0),
        }
        return Ok(());
    }
    let wildcard = rest.contains(['*', 'x', 'X']);
    let rest = rest.strip_prefix('^').unwrap_or(rest).trim();
    let (major, minor, patch, pre) = partial(rest)?;
    if wildcard {
        push(predicates, Op::Ge, major, minor.unwrap_or(0), 0);
        match minor {
            Some(minor) => push(predicates, Op::Lt, major, minor + 1, 0),
            None => push(predicates, Op::Lt, major + 1, 0, 0),
        }
        return Ok(());
    }
    let mut lower = Version::new(major, minor.unwrap_or(0), patch.unwrap_or(0));
    lower.pre = pre;
    predicates.push(Predicate { op: Op::Ge, version: lower });
    match (major, minor, patch) {
        (0, Some(0), Some(patch)) => push(predicates, Op::Lt, 0, 0, patch + 1),
        (0, Some(minor), _) => push(predicates, Op::Lt, 0, minor + 1, 0),
        (major, _, _) => push(predicates, Op::Lt, major + 1, 0, 0),
    }
    Ok(())
}

impl Req {
    pub fn parse(text: &str) -> Result<Req, String> {
        let mut predicates = Vec::new();
        for clause in text.split(',') {
            parse_clause(clause, &mut predicates)?;
        }
        Ok(Req { text: text.trim().to_string(), predicates })
    }

    pub fn any() -> Req {
        Req { text: "*".into(), predicates: Vec::new() }
    }

    pub fn matches(&self, version: &Version) -> bool {
        if version.pre.is_some() && !self.predicates.iter().any(|p| p.version.pre.is_some() && p.version.core() == version.core()) {
            return false;
        }
        self.predicates.iter().all(|predicate| {
            let order = version.cmp(&predicate.version);
            match predicate.op {
                Op::Eq => order == Ordering::Equal,
                Op::Gt => order == Ordering::Greater,
                Op::Ge => order != Ordering::Less,
                Op::Lt => order == Ordering::Less,
                Op::Le => order != Ordering::Greater,
            }
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Req {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepts(req: &str, version: &str) -> bool {
        Req::parse(req).unwrap().matches(&Version::parse(version).unwrap())
    }

    #[test]
    fn caret_tilde_and_wildcards() {
        assert!(accepts("^1.2.3", "1.9.0") && !accepts("^1.2.3", "2.0.0") && !accepts("^1.2.3", "1.2.2"));
        assert!(accepts("^0.2.3", "0.2.9") && !accepts("^0.2.3", "0.3.0"));
        assert!(accepts("^0.0.3", "0.0.3") && !accepts("^0.0.3", "0.0.4"));
        assert!(accepts("1.2", "1.9.9") && !accepts("1.2", "2.0.0"));
        assert!(accepts("~1.2.3", "1.2.9") && !accepts("~1.2.3", "1.3.0"));
        assert!(accepts("~1", "1.9.9") && !accepts("~1", "2.0.0"));
        assert!(accepts("1.*", "1.4.0") && !accepts("1.*", "2.0.0"));
        assert!(accepts("*", "9.9.9"));
        assert!(accepts("=1.2.3", "1.2.3") && !accepts("=1.2.3", "1.2.4"));
    }

    #[test]
    fn comparison_lists_and_prereleases() {
        assert!(accepts(">=1.0.0, <2.0.0", "1.5.0") && !accepts(">=1.0.0, <2.0.0", "2.0.0"));
        assert!(!accepts("^1.0.0", "1.1.0-beta") && accepts("^1.1.0-alpha", "1.1.0-beta"));
        assert!(Version::parse("1.0.0-alpha").unwrap() < Version::parse("1.0.0").unwrap());
        assert!(Version::parse("1.0.0-alpha.2").unwrap() < Version::parse("1.0.0-alpha.10").unwrap());
        assert!(Req::parse("^a.b").is_err());
    }
}
