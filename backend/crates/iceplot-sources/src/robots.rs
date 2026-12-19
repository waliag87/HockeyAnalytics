//! Reading a site's robots.txt the way RFC 9309 describes, plus the widely honoured
//! `Crawl-delay` extension.
//!
//! The crawler finds the group whose `User-agent` line names its product token (case
//! insensitive), or the `*` group when none does. Within the group the longest
//! matching `Allow` or `Disallow` rule decides; on a tie, `Allow` wins.

use std::time::Duration;

/// The rules that apply to one crawler on one host.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Robots {
    rules: Vec<Rule>,
    crawl_delay: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    allow: bool,
    pattern: String,
}

impl Robots {
    /// Everything allowed: a host with no robots.txt.
    pub fn allow_all() -> Self {
        Self::default()
    }

    /// Nothing allowed: what a crawler assumes while robots.txt cannot be read.
    pub fn disallow_all() -> Self {
        Self {
            rules: vec![Rule {
                allow: false,
                pattern: "/".into(),
            }],
            crawl_delay: None,
        }
    }

    /// The rules in `text` for the crawler whose product token is `agent`.
    pub fn parse(text: &str, agent: &str) -> Self {
        let agent = agent.to_ascii_lowercase();
        let mut groups: Vec<Group> = Vec::new();
        // Consecutive User-agent lines share the group that follows them.
        let mut collecting_agents = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            match key.as_str() {
                "user-agent" => {
                    if !collecting_agents {
                        groups.push(Group::default());
                        collecting_agents = true;
                    }
                    if let Some(group) = groups.last_mut() {
                        group.agents.push(value.to_ascii_lowercase());
                    }
                }
                "allow" | "disallow" | "crawl-delay" => {
                    collecting_agents = false;
                    let Some(group) = groups.last_mut() else {
                        continue;
                    };
                    if key == "crawl-delay" {
                        group.crawl_delay = value
                            .parse::<f64>()
                            .ok()
                            .filter(|s| s.is_finite() && *s >= 0.0)
                            .map(Duration::from_secs_f64);
                    } else if !value.is_empty() {
                        // An empty Disallow allows everything: no rule.
                        group.rules.push(Rule {
                            allow: key == "allow",
                            pattern: value.to_owned(),
                        });
                    }
                }
                _ => collecting_agents = false,
            }
        }
        let named = |g: &&Group| {
            g.agents
                .iter()
                .any(|a| a != "*" && agent.starts_with(a.as_str()))
        };
        let wildcard = |g: &&Group| g.agents.iter().any(|a| a == "*");
        let chosen: Vec<&Group> = if groups.iter().any(|g| named(&g)) {
            groups.iter().filter(named).collect()
        } else {
            groups.iter().filter(wildcard).collect()
        };
        Self {
            rules: chosen
                .iter()
                .flat_map(|g| g.rules.iter().cloned())
                .collect(),
            crawl_delay: chosen.iter().filter_map(|g| g.crawl_delay).max(),
        }
    }

    /// Whether the crawler may fetch `path` (with its query string, if any).
    pub fn allows(&self, path: &str) -> bool {
        if path == "/robots.txt" {
            return true;
        }
        self.rules
            .iter()
            .filter_map(|rule| matches(&rule.pattern, path).map(|len| (len, rule.allow)))
            // Longest match wins; on equal length, allow wins (true > false).
            .max()
            .is_none_or(|(_, allow)| allow)
    }

    /// How long the site asks crawlers to wait between requests, if it says.
    pub fn crawl_delay(&self) -> Option<Duration> {
        self.crawl_delay
    }
}

#[derive(Debug, Default)]
struct Group {
    agents: Vec<String>,
    rules: Vec<Rule>,
    crawl_delay: Option<Duration>,
}

/// The length of `pattern` when it matches the start of `path`, honouring `*` (any
/// run of characters) and a trailing `$` (end of path).
fn matches(pattern: &str, path: &str) -> Option<usize> {
    let (body, anchored) = match pattern.strip_suffix('$') {
        Some(body) => (body, true),
        None => (pattern, false),
    };
    glob(body.as_bytes(), path.as_bytes(), anchored).then_some(pattern.len())
}

/// Whether `pattern` matches a prefix of `text` (all of it when `anchored`).
/// Patterns are a few dozen bytes, so plain backtracking is fine.
fn glob(pattern: &[u8], text: &[u8], anchored: bool) -> bool {
    match pattern.split_first() {
        None => !anchored || text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|skip| glob(rest, &text[skip..], anchored)),
        Some((&byte, rest)) => text
            .split_first()
            .is_some_and(|(&first, tail)| first == byte && glob(rest, tail, anchored)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NST_LIKE: &str = "\
User-agent: *
Disallow: /playerreport.php
Disallow: /game.php
Disallow: /linestats.php?
Crawl-delay: 240

User-agent: Bingbot
Disallow: /gameflow.php
Crawl-delay: 240

User-agent: ClaudeBot
User-agent: Claude-User
Disallow: /
";

    #[test]
    fn uses_the_wildcard_group_for_an_unnamed_crawler() {
        let robots = Robots::parse(NST_LIKE, "iceplot");
        assert!(robots.allows("/playerteams.php?fromseason=20242025"));
        assert!(!robots.allows("/game.php?season=20242025&game=20001"));
        assert!(!robots.allows("/linestats.php?team=TOR"));
        // The pattern carries the `?`, so the bare path stays allowed.
        assert!(robots.allows("/linestats.php"));
        assert_eq!(robots.crawl_delay(), Some(Duration::from_secs(240)));
    }

    #[test]
    fn uses_a_named_group_over_the_wildcard_and_shares_stacked_agents() {
        assert!(!Robots::parse(NST_LIKE, "Claude-User").allows("/teamtable.php"));
        assert!(!Robots::parse(NST_LIKE, "claudebot").allows("/"));
        let bing = Robots::parse(NST_LIKE, "bingbot");
        assert!(bing.allows("/game.php"));
        assert!(!bing.allows("/gameflow.php"));
    }

    #[test]
    fn longest_match_wins_and_allow_wins_ties() {
        let robots = Robots::parse(
            "User-agent: *\nDisallow: /data/\nAllow: /data/public/\nAllow: /x\nDisallow: /x\n",
            "iceplot",
        );
        assert!(!robots.allows("/data/private.csv"));
        assert!(robots.allows("/data/public/teams.csv"));
        assert!(robots.allows("/x"));
    }

    #[test]
    fn understands_wildcards_and_end_anchors() {
        let robots = Robots::parse(
            "User-agent: *\nDisallow: /*.zip$\nDisallow: /tmp*/cache\n",
            "iceplot",
        );
        assert!(!robots.allows("/downloads/2024.zip"));
        assert!(robots.allows("/downloads/2024.zip?v=2"));
        assert!(!robots.allows("/tmp-files/cache/a"));
        assert!(robots.allows("/tmp-files/other"));
    }

    #[test]
    fn empty_disallow_comments_and_junk_allow_everything() {
        let robots = Robots::parse(
            "# hello\nUser-agent: * # everyone\nDisallow:\nContent-Signal: ai-train=no\nnonsense\n",
            "iceplot",
        );
        assert_eq!(robots, Robots::allow_all());
        assert!(Robots::parse("", "iceplot").allows("/anything"));
    }

    #[test]
    fn a_site_that_names_nobody_we_are_allows_us() {
        let robots = Robots::parse("User-agent: GPTBot\nDisallow: /\n", "iceplot");
        assert!(robots.allows("/v1/standings/now"));
    }

    #[test]
    fn disallow_all_blocks_everything_but_robots_txt() {
        let robots = Robots::disallow_all();
        assert!(!robots.allows("/"));
        assert!(robots.allows("/robots.txt"));
    }

    #[test]
    fn ignores_unreadable_crawl_delays() {
        let robots = Robots::parse("User-agent: *\nCrawl-delay: soon\n", "iceplot");
        assert_eq!(robots.crawl_delay(), None);
        let robots = Robots::parse("User-agent: *\nCrawl-delay: 0.5\n", "iceplot");
        assert_eq!(robots.crawl_delay(), Some(Duration::from_millis(500)));
    }
}
