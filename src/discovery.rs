//! Project identity is shared across clones. Opening and validation always use the local tree.
use crate::{
    config::{Map, Settings},
    model::{Tree, display},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub fn remote_key(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.contains(['?', '#', '\\']) || raw.starts_with(['/', '.', '~']) {
        return None;
    }
    let addr = if raw.contains("://") {
        raw.to_owned()
    } else {
        let (host, path) = raw.split_once(':')?;
        if host.len() < 2 || host.contains('/') || path.is_empty() {
            return None;
        }
        format!("ssh://{host}/{}", path.trim_start_matches('/'))
    };
    let u = url::Url::parse(&addr).ok()?;
    let default = match u.scheme() {
        "ssh" => 22,
        "https" => 443,
        "http" => 80,
        "git" => 9418,
        _ => return None,
    };
    let host = u.host_str()?.to_ascii_lowercase();
    let port = u
        .port()
        .filter(|p| *p != default)
        .map(|v| format!(":{v}"))
        .unwrap_or_default();
    let path = u.path().trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if path.is_empty() || path.contains("//") {
        return None;
    }
    Some(format!("origin:{host}{port}/{path}"))
}

pub fn project(common: &Path) -> Option<String> {
    let config = git2::Config::open(&common.join("config")).ok()?;
    let mut values = config.multivar("remote.origin.url", None).ok()?;
    let key = remote_key(values.next()?.ok()?.value()?)?;
    values.next().is_none().then_some(key)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskRule {
    pub pattern: String,
    pub enabled: bool,
}
impl Default for TaskRule {
    fn default() -> Self {
        Self {
            pattern: "**/runs/{task}/**".into(),
            enabled: true,
        }
    }
}
impl TaskRule {
    pub fn valid(pattern: &str) -> bool {
        pattern.len() <= 512
            && pattern.split('/').filter(|x| *x == "{task}").count() == 1
            && pattern.split('/').all(|x| {
                matches!(x, "**" | "{task}")
                    || !matches!(x, "" | "." | "..") && !x.contains(['{', '}', '*', '?', '\\'])
            })
    }
    pub fn capture_in(&self, tree: &Tree, settings: &Settings) -> Option<String> {
        // A containing task folder above the configured workspace must not win
        // over a matching task folder inside it, especially for bulk edits.
        if self.pattern.starts_with("**/")
            && let Some(root) = tree
                .container
                .as_deref()
                .or_else(|| settings.source(&tree.path).map(|r| r.path.as_path()))
            && let Ok(local) = tree.path.strip_prefix(root)
            && let Some(id) = self.capture(local)
        {
            return Some(id);
        }
        self.capture(&tree.path)
    }
    pub fn capture(&self, path: &Path) -> Option<String> {
        if !self.enabled || !Self::valid(&self.pattern) {
            return None;
        }
        let parts = path
            .components()
            .filter_map(|x| {
                if let std::path::Component::Normal(v) = x {
                    v.to_str()
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        // Each prefix is visited at most once per token, including adjacent globstars.
        let mut states = vec![None; parts.len() + 1];
        states[0] = Some("");
        for token in self.pattern.split('/') {
            if token == "**" {
                if let Some(i) = states.iter().position(Option::is_some) {
                    let v = states[i];
                    states[i..].fill(v)
                }
            } else {
                for i in (0..parts.len()).rev() {
                    states[i + 1] = states[i].and_then(|t| match token {
                        "{task}" => Some(parts[i]),
                        x if x == parts[i] => Some(t),
                        _ => None,
                    })
                }
                states[0] = None;
            }
        }
        states[parts.len()]
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
    }
}
pub fn assign_task(t: &mut Tree, s: &Settings) {
    let label = t
        .tag
        .valid()
        .map(|l| l.task_id.trim())
        .filter(|x| !x.is_empty());
    let branch = t.branch.strip_prefix("task/").filter(|x| !x.is_empty());
    let dir = s.task_rules.iter().find_map(|rule| rule.capture_in(t, s));
    let sources = [
        ("标签", label),
        ("任务分支", branch),
        ("目录规则", dir.as_deref()),
    ];
    let mut hits = sources.into_iter().filter_map(|(k, id)| id.map(|v| (k, v)));
    let (source, id) = hits.next().unwrap_or(("", ""));
    t.task_source = source.to_owned();
    t.task = id.to_owned();
    t.task_hint = hits
        .filter(|(_, v)| *v != id)
        .map(|(k, v)| format!("{k} · {v}"))
        .collect::<Vec<_>>()
        .join("\n");
}
pub fn short_location<'a>(tree: &Tree, others: impl Iterator<Item = &'a Tree>) -> String {
    let paths: Vec<_> = others
        .filter(|t| t.path != tree.path)
        .map(|t| &t.path)
        .collect();
    if paths.is_empty() {
        return tree.repo_label().to_owned();
    }
    let mut suffix = PathBuf::new();
    for part in tree.path.components().rev() {
        suffix = Path::new(part.as_os_str()).join(suffix);
        if !paths.iter().any(|p| p.ends_with(&suffix)) {
            break;
        }
    }
    display(&suffix)
        .trim_end_matches(std::path::MAIN_SEPARATOR)
        .to_owned()
}
fn distinct_suffix(id: &str, peers: &BTreeSet<String>) -> String {
    let parts = id
        .trim_start_matches("origin:")
        .trim_end_matches("/.git")
        .split(['/', '\\'])
        .collect::<Vec<_>>();
    for n in 2..=parts.len() {
        let suffix = parts[parts.len() - n..].join("/");
        if !peers.iter().any(|p| {
            p != id
                && p.trim_end_matches("/.git")
                    .replace('\\', "/")
                    .ends_with(&suffix)
        }) {
            return parts[parts.len() - n..parts.len() - 1].join("/");
        }
    }
    id.trim_start_matches("origin:").to_owned()
}
pub fn group_projects(trees: &mut [Tree]) {
    let mut names = Map::<BTreeSet<String>>::new();
    for t in trees.iter() {
        names
            .entry(t.repository().to_owned())
            .or_default()
            .insert(t.repo.clone());
    }
    for t in trees.iter_mut() {
        if names[t.repository()].len() > 1
            && let Some((_, name)) = t.project.rsplit_once('/')
        {
            t.repo = name.to_owned()
        }
    }
    let mut local = BTreeMap::new();
    let mut locations = Map::<BTreeSet<String>>::new();
    for t in trees.iter() {
        let rank = (
            matches!(t.detected.as_str(), "目录" | "文档"),
            !t.main,
            &t.path,
            &t.detected,
            t.repository(),
        );
        let best = local.entry(&t.common).or_insert(rank);
        if rank < *best {
            *best = rank
        }
        locations
            .entry(t.repo.clone())
            .or_default()
            .insert(t.repository().to_owned());
    }
    let mut langs = Map::<BTreeSet<String>>::new();
    for (_, _, _, kind, key) in local.into_values() {
        langs
            .entry(key.to_owned())
            .or_default()
            .insert(kind.clone());
    }
    for t in trees.iter_mut() {
        let kinds = &langs[t.repository()];
        let mut strong = kinds
            .iter()
            .filter(|k| !matches!(k.as_str(), "目录" | "文档"));
        let first = strong.next().or_else(|| kinds.first()).unwrap();
        t.detected = if strong.next().is_some() {
            "目录".into()
        } else {
            first.clone()
        };
        let peers = &locations[&t.repo];
        t.repo_display = if peers.len() > 1 {
            format!("{} · {}", t.repo, distinct_suffix(t.repository(), peers))
        } else {
            String::new()
        };
    }
    let mut sets = Map::<Vec<usize>>::new();
    for (i, t) in trees.iter_mut().enumerate() {
        t.qualifier.clear();
        if t.tag.valid().is_none() {
            sets.entry(format!("{}\0{}", t.repository(), t.revision()))
                .or_default()
                .push(i);
            if !t.task.is_empty() {
                sets.entry(format!("task\0{}\0{}", t.repository(), t.task_key()))
                    .or_default()
                    .push(i);
            }
        }
    }
    for set in sets.values().filter(|v| v.len() > 1) {
        for &i in set {
            let q = short_location(&trees[i], set.iter().map(|&j| &trees[j]));
            if q.len() > trees[i].qualifier.len() {
                trees[i].qualifier = q
            }
        }
    }
}

// Leave conflicting legacy values in place until a project-level choice is saved.
pub fn migrate(s: &mut Settings, trees: &[Tree]) -> bool {
    let mut groups = Map::<BTreeSet<String>>::new();
    for t in trees
        .iter()
        .filter(|t| !t.project.is_empty() && !t.unverified)
    {
        groups
            .entry(t.project.clone())
            .or_default()
            .insert(t.local_key().into());
    }
    let mut changed = false;
    for (project, keys) in groups {
        for prefs in [&mut s.repo_apps, &mut s.repo_types] {
            let values: BTreeSet<_> = keys.iter().filter_map(|k| prefs.get(k).cloned()).collect();
            if values.len() == 1 && !prefs.contains_key(&project) {
                prefs.insert(project.clone(), values.into_iter().next().unwrap());
                for key in &keys {
                    prefs.remove(key);
                }
                changed = true;
            }
        }
    }
    changed
}
