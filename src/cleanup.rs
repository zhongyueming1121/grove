//! List selection is only a proposal. The disk and remote checks in
//! maintenance run on the exact set of proposed paths before confirmation.
use crate::{
    config::Settings,
    model::{Tree, display},
    query::{Filter, Row, member_order, natural},
};
use chrono::{DateTime, Local, Months};
use std::collections::{BTreeMap, BTreeSet};

pub struct Candidate {
    pub key: String,
    pub name: String,
    pub version: String,
    pub last: Option<i64>,
    pub members: Vec<usize>,
    pub selectable: bool,
    pub recommended: bool,
}

pub struct Batch {
    pub tasks: bool,
    pub items: Vec<Candidate>,
    pub picked: BTreeSet<String>,
    pub latest: BTreeSet<String>,
    pub before: Option<i64>,
    anchor: Option<usize>,
}

fn workspace(t: &Tree, s: &Settings) -> String {
    let path = t.via.as_deref().unwrap_or(&t.path);
    s.source(path)
        .map(|root| display(root.owner.as_ref().unwrap_or(&root.path)))
        .unwrap_or_default()
}

pub fn protected(t: &Tree, s: &Settings) -> bool {
    t.main || t.unverified || s.roots.iter().any(|r| r.path.starts_with(&t.path))
}

impl Batch {
    pub fn new(trees: &[Tree], s: &Settings, filter: &Filter, now: DateTime<Local>) -> Self {
        let before = now
            .checked_sub_months(Months::new(1))
            .map(|d| d.timestamp());
        let mut latest = BTreeMap::<String, &str>::new();
        let mut groups = BTreeMap::<&str, Vec<usize>>::new();
        for (i, t) in trees.iter().enumerate() {
            if !t.task_identity.is_empty() {
                groups.entry(&t.task_identity).or_default().push(i);
            }
            let version = t.iteration(s.prefix).0;
            if !version.is_empty() && !t.unverified {
                let high = latest.entry(workspace(t, s)).or_insert(version);
                if natural(version, high).is_gt() {
                    *high = version;
                }
            }
        }
        // Ignore presentation folds but retain the active query, scope and ordering.
        let mut f = filter.clone();
        f.folded.clear();
        f.expanded = Some(BTreeSet::new());
        let tasks = f.task_view();
        let mut items = Vec::new();
        let mut shown = BTreeSet::new();
        for row in f.run(trees, s, now).rows {
            let (key, name, version, mut members) = match row {
                Row::Task(t) if tasks && t.total > 0 => {
                    let Some(members) = groups.remove(t.identity.as_str()) else {
                        continue;
                    };
                    (t.identity, t.title, t.iteration, members)
                }
                Row::Tree(i) if !tasks => {
                    let t = &trees[i];
                    (
                        t.id(),
                        t.title(),
                        t.iteration(s.prefix).0.to_string(),
                        vec![i],
                    )
                }
                _ => continue,
            };
            members.sort_by(|&a, &b| member_order(&trees[a], &trees[b]));
            let last = members
                .iter()
                .try_fold(i64::MIN, |stamp, &i| trees[i].changed.map(|v| v.max(stamp)));
            let selectable = members.iter().any(|&i| !protected(&trees[i], s));
            let mut prior = !version.is_empty();
            for &i in &members {
                let t = &trees[i];
                let ver = t.iteration(s.prefix).0;
                if let Some(&high) = latest.get(&workspace(t, s)) {
                    shown.insert(high.to_owned());
                    if ver.is_empty() || !natural(ver, high).is_lt() {
                        prior = false;
                    }
                } else {
                    prior = false;
                }
                if t.unverified || t.changes.has_pending() {
                    prior = false;
                }
            }
            let recommended =
                selectable && prior && last.zip(before).is_some_and(|(time, cut)| time < cut);
            items.push(Candidate {
                key,
                name,
                version,
                last,
                members,
                selectable,
                recommended,
            });
        }
        Self {
            tasks,
            items,
            picked: BTreeSet::new(),
            latest: shown,
            before,
            anchor: None,
        }
    }

    pub fn select(&mut self, recommended: bool) {
        self.anchor = None;
        self.picked = self
            .items
            .iter()
            .filter(|c| {
                if recommended {
                    c.recommended
                } else {
                    c.selectable
                }
            })
            .map(|c| c.key.clone())
            .collect();
    }

    pub fn clear(&mut self) {
        self.picked.clear();
        self.anchor = None;
    }

    pub fn toggle(&mut self, i: usize, range: bool) {
        let Some(item) = self.items.get(i).filter(|c| c.selectable) else {
            return;
        };
        let start = if range { self.anchor.unwrap_or(i) } else { i };
        let check = if start == i {
            !self.picked.contains(&item.key)
        } else {
            self.picked.contains(&self.items[start].key)
        };
        for row in &self.items[start.min(i)..=start.max(i)] {
            if row.selectable && check {
                self.picked.insert(row.key.clone());
            } else {
                self.picked.remove(&row.key);
            }
        }
        self.anchor = Some(start);
    }

    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.items
            .iter()
            .filter(|c| c.selectable && self.picked.contains(&c.key))
            .flat_map(|c| c.members.iter().copied())
    }
}
