//! Which apps match what was typed, best first.

/// `None` when the app does not match. Higher is better.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    let words = || name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let shorter_first = -(name.chars().count().min(99) as i32);
    let kind = if name.starts_with(&query) {
        1000
    } else if words().any(|w| w.starts_with(&query)) || name.contains(&format!(" {query}")) {
        800
    } else if words().filter_map(|w| w.chars().next()).collect::<String>().starts_with(&query) {
        700 // "vsc" finds Visual Studio Code
    } else if name.contains(&query) {
        500
    } else if query.contains(' ') && query.split_whitespace().all(|q| name.contains(q)) {
        400
    } else if query.chars().count() >= 3 && in_order(&query, &name) {
        100 // a missed letter
    } else {
        return None;
    };
    Some(kind + shorter_first)
}

fn in_order(query: &str, name: &str) -> bool {
    let mut letters = name.chars();
    query.chars().filter(|c| !c.is_whitespace()).all(|q| letters.any(|n| n == q))
}

/// Indexes of the matching names. Equal matches keep the order they came in.
pub fn search<'a>(query: &str, names: impl Iterator<Item = &'a str>) -> Vec<usize> {
    let mut found: Vec<(i32, usize)> = names.enumerate().filter_map(|(i, n)| Some((score(query, n)?, i))).collect();
    found.sort_by_key(|&(s, i)| (-s, i));
    found.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [&str; 7] = ["Calculator", "Google Chrome", "Paint", "Visual Studio", "Visual Studio Code", "Windows PowerShell", "Zoë’s Ürün"];

    fn first(q: &str) -> Option<&'static str> {
        search(q, APPS.iter().copied()).first().map(|&i| APPS[i])
    }

    #[test]
    fn finds_what_people_type() {
        assert_eq!(first("calc"), Some("Calculator"));
        assert_eq!(first("chrome"), Some("Google Chrome"));
        assert_eq!(first("vsc"), Some("Visual Studio Code"));
        assert_eq!(first("CODE studio"), Some("Visual Studio Code"));
        assert_eq!(first("shell"), Some("Windows PowerShell"));
        assert_eq!(first("clcultr"), Some("Calculator"));
        assert_eq!(first("ürün"), Some("Zoë’s Ürün"));
        assert_eq!(first("visual studio"), Some("Visual Studio"));
        assert_eq!(first("nothing like it"), None);
    }

    #[test]
    fn an_empty_search_keeps_the_order() {
        assert_eq!(search("  ", APPS.iter().copied()), (0..APPS.len()).collect::<Vec<_>>());
    }
}
