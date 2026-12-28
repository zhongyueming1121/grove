use crate::i18n::tr;
use crate::{
    config::{Settings, TaskInfo},
    model::Tree,
};
use anyhow::{Result, anyhow, ensure};
use chrono::{DateTime, Local, Months, NaiveDate, NaiveDateTime, TimeZone};
use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashMap},
    path::PathBuf,
};

/// Text only. Live status predicates must never come from a cached string.
#[derive(Default)]
pub struct SearchIndex(Vec<String>);

impl SearchIndex {
    pub fn build(trees: &[Tree], s: &Settings) -> Self {
        Self(trees.iter().map(|t| search_text(t, s)).collect())
    }
}

fn search_text(t: &Tree, s: &Settings) -> String {
    let label = t
        .tag
        .valid()
        .map(|l| format!("{} {} {}", l.purpose, l.features.join(" "), l.task_name))
        .unwrap_or_default();
    let info = s
        .task_info
        .get(&t.task_identity)
        .map(TaskInfo::search_text)
        .unwrap_or_else(|| {
            if t.task_key().is_empty() {
                String::new()
            } else {
                TaskInfo::default().status().into()
            }
        });
    format!(
        "{} {} {} {} {} {} {} {} {} {} {} {} {} {}",
        info,
        t.iteration(s.prefix).0,
        t.title(),
        t.id(),
        t.repo,
        t.branch,
        t.sha,
        t.task_title,
        t.record_title,
        t.task,
        label,
        t.language(s),
        crate::i18n::project_type(t.language(s)),
        t.modules.join(" ")
    )
    .to_lowercase()
}

pub fn searches_changes(query: &str) -> bool {
    query.split_whitespace().any(|term| {
        matches!(
            term.to_ascii_lowercase().as_str(),
            "有改动" | "已提交" | "未提交" | "changed" | "committed" | "uncommitted"
        )
    })
}

pub fn stamp(ts: Option<i64>, format: &str) -> String {
    ts.and_then(|n| Local.timestamp_opt(n, 0).single())
        .map(|v| v.format(format).to_string())
        .unwrap_or_else(|| "—".into())
}
fn bound(input: &str, end: bool) -> Result<i64> {
    let value = input.trim();
    let local = if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        date.and_hms_opt(if end { 23 } else { 0 }, if end { 59 } else { 0 }, 0)
            .unwrap()
    } else {
        NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M")
            .map_err(|_| anyhow!(tr("请填写日期，如 2026-12-25 18:30")))?
    };
    let date = Local.from_local_datetime(&local);
    (if end { date.latest() } else { date.earliest() })
        .map(|t| t.timestamp() + if end { 59 } else { 0 })
        .ok_or_else(|| anyhow!(tr("本地时间无效")))
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Period {
    #[default]
    All,
    Week,
    Month,
    Between(i64, i64),
    Unknown,
}
impl Period {
    pub fn custom(a: &str, b: &str) -> Result<Self> {
        let (a, b) = (bound(a, false)?, bound(b, true)?);
        ensure!(a <= b, tr("开始时间必须早于结束时间"));
        Ok(Self::Between(a, b))
    }
    pub fn matches(&self, stamp: Option<i64>, now: DateTime<Local>) -> bool {
        if *self == Self::All {
            return true;
        }
        let Some(t) = stamp else {
            return *self == Self::Unknown;
        };
        match self {
            Self::All => true,
            Self::Unknown => false,
            Self::Week => (now.timestamp() - 604800..=now.timestamp()).contains(&t),
            Self::Month => now
                .checked_sub_months(Months::new(1))
                .is_some_and(|from| (from.timestamp()..=now.timestamp()).contains(&t)),
            Self::Between(a, b) => (*a..=*b).contains(&t),
        }
    }
    pub fn title(&self) -> &'static str {
        match self {
            Self::All => tr("全部时间"),
            Self::Week => tr("1 周内"),
            Self::Month => tr("1 个月内"),
            Self::Between(..) => tr("自定义"),
            Self::Unknown => tr("时间未知"),
        }
    }
}
pub const UNLABELED: usize = 1;
pub const DETACHED: usize = 2;
pub const UNASSIGNED: usize = 3;
pub const TASKS: usize = 4;
pub const FAVORITE_TASKS: usize = 5;
pub const RECENT_TASKS: usize = 6;
pub const HISTORY: usize = 7;
pub const SCOPES: [&str; 8] = [
    "全部工作树",
    "待标注",
    "分离 HEAD",
    "未关联任务",
    "我的任务",
    "收藏的任务",
    "最近进行",
    "历史任务",
];
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub phase: Option<usize>,
    pub changed_only: bool,
    pub scope: usize,
    pub repo: String,
    pub task: String,
    pub query: String,
    pub lang: String,
    pub iteration: String,
    pub period: Period,
    pub folded: BTreeSet<String>,
    pub expanded: Option<BTreeSet<String>>,
    pub selection: PathBuf,
}
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRow {
    pub key: String,
    pub identity: String,
    pub title: String,
    pub iteration: String,
    pub stamp: Option<i64>,
    pub recent: Option<i64>,
    pub total: usize,
    pub matched: usize,
    pub modified: usize,
    pub open: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Task(TaskRow),
    Group(String, usize),
    Tree(usize),
}
#[derive(Default, Debug, Clone)]
pub struct Results {
    pub rows: Vec<Row>,
    pub visible: Vec<usize>,
    pub count: usize,
    pub first: Option<usize>,
    pub task_count: usize,
    pub member_names: HashMap<usize, String>,
}
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    while !a.is_empty() && !b.is_empty() {
        let cmp = if a[0].is_ascii_digit() && b[0].is_ascii_digit() {
            let n = a.iter().take_while(|c| c.is_ascii_digit()).count();
            let m = b.iter().take_while(|c| c.is_ascii_digit()).count();
            let aa = &a[..n];
            let bb = &b[..m];
            a = &a[n..];
            b = &b[m..];
            let x = &aa[aa.iter().take_while(|&&c| c == b'0').count()..];
            let y = &bb[bb.iter().take_while(|&&c| c == b'0').count()..];
            x.len().cmp(&y.len()).then_with(|| x.cmp(y))
        } else {
            let v = a[0].to_ascii_lowercase().cmp(&b[0].to_ascii_lowercase());
            a = &a[1..];
            b = &b[1..];
            v
        };
        if cmp != Ordering::Equal {
            return cmp;
        }
    }
    a.len().cmp(&b.len())
}
pub fn compare(a: &Tree, b: &Tree, s: &Settings) -> Ordering {
    let dir = |order: Ordering| if s.desc { order.reverse() } else { order };
    let cmp = |a: &str, b: &str| {
        a.is_empty()
            .cmp(&b.is_empty())
            .then_with(|| dir(natural(a, b)))
    };
    let ts = |t: &Tree| match s.sort {
        6 => t.created,
        7 | 8 if s.created => t.created,
        _ => t.changed,
    };
    let result = match s.sort {
        0 => cmp(a.iteration(s.prefix).0, b.iteration(s.prefix).0),
        1 => cmp(&a.title(), &b.title()),
        2 => cmp(&a.repo, &b.repo),
        3 => cmp(a.revision(), b.revision()),
        4 => cmp(a.language(s), b.language(s)),
        _ => {
            let (x, y) = (ts(a), ts(b));
            x.is_none().cmp(&y.is_none()).then_with(|| dir(x.cmp(&y)))
        }
    };
    result.then_with(|| a.path.cmp(&b.path))
}
pub fn group(t: &Tree, s: &Settings) -> String {
    let v = match s.group {
        1 => return String::new(),
        2 => t.repo_label(),
        3 => t.iteration(s.prefix).0,
        _ => &t.task_title,
    };
    if v.is_empty() {
        if s.group == 3 {
            tr("未标明")
        } else {
            tr("未关联任务")
        }
        .to_owned()
    } else {
        v.to_owned()
    }
}
pub fn member_order(a: &Tree, b: &Tree) -> Ordering {
    let manager = |t: &Tree| t.branch.starts_with("task/") && t.detected == "目录";
    manager(b)
        .cmp(&manager(a))
        .then_with(|| natural(&a.repo, &b.repo))
        .then_with(|| a.path.cmp(&b.path))
}
impl Filter {
    pub fn task_view(&self) -> bool {
        matches!(self.scope, TASKS | FAVORITE_TASKS | RECENT_TASKS | HISTORY)
    }

    pub fn active_sort(&self, s: &Settings) -> usize {
        match (self.scope, s.sort) {
            (RECENT_TASKS, _) => 7,
            (TASKS | FAVORITE_TASKS | HISTORY, 1..=4) | (0..=UNASSIGNED, 7 | 8) => {
                5 + usize::from(s.created)
            }
            _ => s.sort,
        }
    }
    fn task_rows(
        &self,
        trees: &[Tree],
        s: &Settings,
        order: Vec<usize>,
        now: DateTime<Local>,
    ) -> Results {
        let mut result = Results {
            count: order.len(),
            ..Default::default()
        };
        let mut all = HashMap::<&str, Vec<&Tree>>::new();
        for t in trees.iter().filter(|t| !t.task_key().is_empty()) {
            all.entry(t.task_key()).or_default().push(t);
        }
        let mut groups = HashMap::<&str, Vec<usize>>::new();
        for i in order {
            groups.entry(trees[i].task_key()).or_default().push(i);
        }
        result.task_count = groups.len();
        let mut tasks = Vec::with_capacity(groups.len());
        for (key, mut members) in groups {
            let peers = &all[key];
            let versions: BTreeSet<_> = peers
                .iter()
                .map(|t| t.iteration(s.prefix).0)
                .filter(|v| !v.is_empty())
                .collect();
            let iteration = match versions.len() {
                0 => "",
                1 => *versions.first().unwrap(),
                _ => tr("多迭代"),
            };
            let stamp = members
                .iter()
                .filter_map(|&i| trees[i].stamp(s.created))
                .max();
            let recent = s
                .task_info
                .get(&peers[0].task_identity)
                .map(|m| m.edited.max(m.last_open))
                .filter(|&v| v > 0);
            members.sort_by(|&i, &j| member_order(&trees[i], &trees[j]));
            let row = TaskRow {
                key: key.into(),
                identity: peers[0].task_identity.clone(),
                title: peers[0].task_title.clone(),
                iteration: iteration.into(),
                stamp,
                recent,
                total: peers.len(),
                matched: members.len(),
                modified: members
                    .iter()
                    .filter(|&&i| trees[i].changes.has_changes())
                    .count(),
                open: false,
            };
            tasks.push((row, members));
        }
        if self.scope == HISTORY
            && !self.changed_only
            && self.lang.is_empty()
            && self.repo.is_empty()
            && self.task.is_empty()
        {
            let seen: BTreeSet<_> = trees.iter().map(|t| &t.task_identity).collect();
            for (id, h) in &s.history {
                let m = s.task_info.get(id).cloned().unwrap_or_default();
                if seen.contains(id)
                    || self.phase.is_some_and(|p| p != m.phase_index())
                    || !self.period.matches(h.stamp, now)
                    || !self.iteration.is_empty()
                        && !h.versions.contains(&self.iteration)
                        && !(self.iteration == "—" && h.versions.is_empty())
                {
                    continue;
                }
                let text = format!(
                    "{} {} {} {:?} {:?}",
                    h.title,
                    h.id,
                    m.search_text(),
                    h.versions,
                    h.members
                )
                .to_lowercase();
                if !self
                    .query
                    .to_lowercase()
                    .split_whitespace()
                    .all(|word| text.contains(word))
                {
                    continue;
                }
                let iteration = if h.versions.len() > 1 {
                    tr("多迭代").into()
                } else {
                    h.versions.first().cloned().unwrap_or_default()
                };
                tasks.push((
                    TaskRow {
                        key: id.clone(),
                        identity: id.clone(),
                        title: h.title.clone(),
                        iteration,
                        stamp: h.stamp,
                        recent: Some(m.edited.max(m.last_open)),
                        total: 0,
                        matched: 0,
                        modified: 0,
                        open: false,
                    },
                    Vec::new(),
                ));
            }
            result.task_count = tasks.len();
        }
        let sort = self.active_sort(s);
        tasks.sort_by(|(a, _), (b, _)| {
            if s.by_iteration && a.iteration != b.iteration {
                return a
                    .iteration
                    .is_empty()
                    .cmp(&b.iteration.is_empty())
                    .then_with(|| natural(&b.iteration, &a.iteration))
                    .then_with(|| a.iteration.cmp(&b.iteration));
            }
            let dir = |o: Ordering| {
                if s.desc || self.scope == RECENT_TASKS {
                    o.reverse()
                } else {
                    o
                }
            };
            let ord = match sort {
                0 => a
                    .iteration
                    .is_empty()
                    .cmp(&b.iteration.is_empty())
                    .then_with(|| dir(natural(&a.iteration, &b.iteration))),
                8 => dir(natural(&a.title, &b.title)),
                _ => {
                    let (x, y) = if sort == 7 {
                        (a.recent, b.recent)
                    } else {
                        (a.stamp, b.stamp)
                    };
                    x.is_none().cmp(&y.is_none()).then_with(|| dir(x.cmp(&y)))
                }
            };
            ord.then_with(|| a.key.cmp(&b.key))
        });
        let filtered = self.changed_only
            || !self.query.is_empty()
            || !self.task.is_empty()
            || !self.repo.is_empty()
            || !self.iteration.is_empty()
            || !self.lang.is_empty()
            || self.period != Period::All;
        let mut counts = HashMap::new();
        if s.by_iteration {
            for (task, _) in &tasks {
                *counts.entry(task.iteration.clone()).or_insert(0usize) += 1;
            }
        }
        for (n, (mut task, members)) in tasks.into_iter().enumerate() {
            if s.by_iteration {
                let name = if task.iteration.is_empty() {
                    tr("未指定迭代")
                } else {
                    &task.iteration
                };
                if let Some(count) = counts.remove(&task.iteration) {
                    result.rows.push(Row::Group(name.to_owned(), count));
                }
                if self.folded.contains(name) {
                    continue;
                }
            }
            task.open = self
                .expanded
                .as_ref()
                .map_or(filtered || n == 0, |e| e.contains(&task.key));
            task.open &= !members.is_empty();
            let open = task.open;
            result.rows.push(Row::Task(task));
            if !open {
                continue;
            }
            for i in members {
                let t = &trees[i];
                let peers = all[t.task_key()]
                    .iter()
                    .copied()
                    .filter(|v| v.repository() == t.repository());
                result
                    .member_names
                    .insert(i, crate::discovery::short_location(t, peers));
                result.visible.push(i);
                result.rows.push(Row::Tree(i));
            }
        }
        result.first = result.visible.first().copied();
        result
    }
    /// Quick Open searches across repositories, retaining explicit constraints
    /// on which code versions and languages the user is considering.
    pub fn quick_scope(&self) -> Self {
        Self {
            period: self.period.clone(),
            iteration: self.iteration.clone(),
            lang: self.lang.clone(),
            ..Default::default()
        }
    }

    pub fn quick_trees(
        &self,
        query: &str,
        trees: &[Tree],
        s: &Settings,
        now: DateTime<Local>,
    ) -> Vec<usize> {
        self.quick_indexed(query, trees, s, now, &SearchIndex::default())
    }
    pub fn quick_indexed(
        &self,
        query: &str,
        trees: &[Tree],
        s: &Settings,
        now: DateTime<Local>,
        index: &SearchIndex,
    ) -> Vec<usize> {
        let mut f = self.quick_scope();
        f.query = query.to_lowercase();
        let mut rows: Vec<_> = trees
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                f.matches_indexed(t, s, now, &f.query, index.0.get(i))
                    .then_some(i)
            })
            .collect();
        rows.sort_by_key(|&i| (std::cmp::Reverse(trees[i].stamp(s.created)), &trees[i].path));
        rows
    }
    pub fn matches(&self, t: &Tree, s: &Settings, now: DateTime<Local>) -> bool {
        self.matches_indexed(t, s, now, &self.query.to_lowercase(), None)
    }
    fn matches_indexed(
        &self,
        t: &Tree,
        s: &Settings,
        now: DateTime<Local>,
        query: &str,
        cached: Option<&String>,
    ) -> bool {
        if self.scope == HISTORY {
            return false;
        }
        if self.task_view() && self.changed_only && !t.changes.has_changes() {
            return false;
        }
        let info = s.task_info.get(&t.task_identity);
        if self.task_view()
            && (t.task_key().is_empty()
                || self
                    .phase
                    .is_some_and(|p| p != info.map_or(0, TaskInfo::phase_index))
                || (self.scope == RECENT_TASKS
                    && !info.is_some_and(|m| m.edited > 0 || m.last_open > 0)))
        {
            return false;
        }
        let iteration = t.iteration(s.prefix).0;
        if (!self.lang.is_empty() && self.lang != t.language(s))
            || (!self.repo.is_empty() && t.repository() != self.repo)
            || (!self.task.is_empty() && t.task_key() != self.task)
            || (!self.iteration.is_empty()
                && self.iteration
                    != if iteration.is_empty() {
                        "—"
                    } else {
                        iteration
                    })
            || !self.period.matches(t.stamp(s.created), now)
            || match self.scope {
                UNLABELED => t.tag.valid().is_some(),
                DETACHED => !t.branch.is_empty(),
                UNASSIGNED => !t.task_key().is_empty(),
                TASKS => t.task_key().is_empty(),
                FAVORITE_TASKS => {
                    t.task_identity.is_empty() || !s.task_stars.contains(&t.task_identity)
                }
                _ => false,
            }
        {
            return false;
        }
        if query.is_empty() {
            return true;
        }
        let owned;
        let text = match cached {
            Some(v) => v,
            None => {
                owned = search_text(t, s);
                &owned
            }
        };
        query.split_whitespace().all(|term| match term {
            "有改动" | "changed" => t.changes.has_changes(),
            "未提交" | "uncommitted" => t.changes.has_pending(),
            "已提交" | "committed" => t.changes.committed == Some(true),
            _ => text.contains(term),
        })
    }
    pub fn run(&self, trees: &[Tree], s: &Settings, now: DateTime<Local>) -> Results {
        self.run_indexed(trees, s, now, &SearchIndex::default())
    }
    pub fn run_indexed(
        &self,
        trees: &[Tree],
        s: &Settings,
        now: DateTime<Local>,
        index: &SearchIndex,
    ) -> Results {
        let query = self.query.to_lowercase();
        let mut result = Results::default();
        let mut order = Vec::new();
        for (i, t) in trees.iter().enumerate() {
            if self.matches_indexed(t, s, now, &query, index.0.get(i)) {
                result.count += 1;
                order.push(i)
            }
        }
        if self.task_view() {
            return self.task_rows(trees, s, order, now);
        }
        order.sort_by(|&a, &b| compare(&trees[a], &trees[b], s));
        let mut groups: Vec<(String, Vec<usize>)> = vec![];
        let mut keys = HashMap::new();
        for i in order {
            let key = group(&trees[i], s);
            let identity = if s.group == 0 {
                trees[i].task_key()
            } else {
                key.as_str()
            };
            let id = *keys.entry(identity.to_owned()).or_insert_with(|| {
                groups.push((key, vec![]));
                groups.len() - 1
            });
            groups[id].1.push(i);
        }
        for (key, items) in groups {
            if !key.is_empty() {
                result.rows.push(Row::Group(key.clone(), items.len()));
                if self.folded.contains(&key) {
                    continue;
                }
            }
            for i in items {
                result.visible.push(i);
                result.rows.push(Row::Tree(i));
            }
        }
        result.first = result.visible.first().copied();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_order_is_transitive_for_dotted_versions() {
        let mut versions = ["2028.0.1.1", "2027.0.12.1", "2027.0.2.2", "2027.0.2.1"];
        versions.sort_by(|a, b| natural(a, b));
        assert_eq!(
            versions,
            ["2027.0.2.1", "2027.0.2.2", "2027.0.12.1", "2028.0.1.1"]
        );
    }
    #[test]
    fn unknown_date_only_matches_all_and_unknown() {
        let now = Local::now();
        for period in [Period::Week, Period::Month, Period::Between(0, i64::MAX)] {
            assert!(!period.matches(None, now))
        }
        assert!(Period::All.matches(None, now));
        assert!(Period::Unknown.matches(None, now));
    }
    #[test]
    fn a_new_session_carries_no_search_state() {
        let f = Filter::default();
        assert_eq!(f.scope, 0);
        assert!(
            f.query.is_empty()
                && f.task.is_empty()
                && f.lang.is_empty()
                && f.repo.is_empty()
                && f.folded.is_empty()
        );
        assert_eq!(f.period, Period::All);
    }
}
