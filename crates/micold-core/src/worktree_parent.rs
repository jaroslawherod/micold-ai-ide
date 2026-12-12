//! Worktree ids and parent links (spec 1857): the pure rules over one project's two maps, so the
//! daemon's catalog only decides *when* to apply them and what is live.
//!
//! A link stores ids, never names. A worktree that is deleted is *retired*: its id and its own link
//! go, and every link that pointed at it is marked removed (a tombstone). A later worktree with the
//! same directory name gets a fresh id, so it adopts nothing (FR-007).

use crate::depth::{Depth, DepthRefusal, MaxDepth};
use crate::worktree::{ParentLink, ParentRef, ParentState, WorktreeId};
use std::collections::{BTreeMap, BTreeSet};

/// `dir_name` to id, one project.
pub type Ids = BTreeMap<String, WorktreeId>;
/// Child id to its link, one project.
pub type Links = BTreeMap<WorktreeId, ParentLink>;

/// The name `default` has as a parent, in ref form.
const DEFAULT_NAME: &str = crate::mcp::tools::WorktreeRef::DEFAULT;

/// A parent as the creator names it: the project root, or a worktree by directory name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParentChoice {
    Default,
    Worktree(String),
}

/// A link resolved for display: the parent's current name (its last one when removed) and state.
/// `root` is a link to the project root, so a live worktree directory named `default` is told
/// apart from it by the link, never by the name (spec 1945).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentView {
    pub name: String,
    pub state: ParentState,
    pub root: bool,
    /// The parent's depth (spec 2286): 0 for the root, the live parent's depth, or the child's
    /// stored depth − 1 for a removed parent (1 when nothing is stored).
    pub parent_depth: u8,
}

impl ParentView {
    /// The label the sidebar shows (FR-010): `display` names a live or removed parent by its
    /// directory name, and answers the parent's display name (a rename override), or itself.
    pub fn label(&self, display: impl Fn(&str) -> String) -> crate::worktree::ParentLabel {
        crate::worktree::ParentLabel {
            name: if self.root {
                self.name.clone()
            } else {
                display(&self.name)
            },
            removed: self.state == ParentState::Removed,
        }
    }

    /// The parent's directory while it is a live worktree (#2174, FR-022): `None` for the project
    /// root and for a removed or no longer known parent, which the client nests under the root.
    pub fn live_dir(&self) -> Option<&str> {
        (!self.root && self.state == ParentState::Known).then_some(self.name.as_str())
    }

    /// What a `WorktreeSnapshot` carries of this parent: its [label](Self::label) and its
    /// [live directory](Self::live_dir).
    pub fn wire(
        &self,
        display: impl Fn(&str) -> String,
    ) -> (crate::worktree::ParentLabel, Option<String>) {
        (self.label(display), self.live_dir().map(str::to_owned))
    }
}

/// The depth of the worktree `child` (spec 2286 D1): its stored depth, else derived from its link:
/// no link is 1, parent `default` 1, a live parent's depth + 1, a removed parent 2. Bounded by the
/// number of links and saturating, so it never loops.
fn depth_by_id(ids: &Ids, links: &Links, child: WorktreeId) -> u8 {
    let mut above = 0u8;
    let mut current = child;
    for _ in 0..=links.len() {
        let Some(link) = links.get(&current) else {
            return above.saturating_add(1);
        };
        if let Some(depth) = link.depth {
            return above.saturating_add(depth);
        }
        match link.parent {
            ParentRef::Default => return above.saturating_add(1),
            ParentRef::Worktree(parent)
                if !link.removed && ids.values().any(|id| *id == parent) =>
            {
                above = above.saturating_add(1);
                current = parent;
            }
            ParentRef::Worktree(_) => return above.saturating_add(2),
        }
    }
    above.saturating_add(1)
}

/// Store the derived depth on every link lacking one. Returns whether any link changed.
fn backfill(ids: &Ids, links: &mut Links) -> bool {
    let missing: Vec<(WorktreeId, u8)> = links
        .iter()
        .filter(|(_, link)| link.depth.is_none())
        .map(|(child, _)| (*child, depth_by_id(ids, links, *child)))
        .collect();
    for (child, depth) in &missing {
        if let Some(link) = links.get_mut(child) {
            link.depth = Some(*depth);
        }
    }
    !missing.is_empty()
}

fn retire(ids: &mut Ids, links: &mut Links, dir: &str) {
    if !ids.contains_key(dir) {
        return;
    }
    // Before the chain loses `dir`, so its descendants keep the depth they have now.
    backfill(ids, links);
    let Some(id) = ids.remove(dir) else { return };
    links.remove(&id);
    for link in links.values_mut() {
        if link.parent == ParentRef::Worktree(id) {
            link.removed = true;
        }
    }
}

/// Bring the maps in line with `live`, the directory names the caller holds to exist: mint an id
/// for each live worktree without one, retire the ids of worktrees no longer live, keep each live
/// parent's `last_name` current. Returns whether anything changed.
pub fn reconcile(ids: &mut Ids, links: &mut Links, live: &BTreeSet<String>) -> bool {
    let mut changed = false;
    for dir in live {
        if !ids.contains_key(dir) {
            ids.insert(dir.clone(), WorktreeId::mint());
            changed = true;
        }
    }
    let dead: Vec<String> = ids.keys().filter(|d| !live.contains(*d)).cloned().collect();
    changed |= !dead.is_empty();
    for dir in dead {
        retire(ids, links, &dir);
    }
    let names: BTreeMap<WorktreeId, &String> = ids.iter().map(|(d, id)| (*id, d)).collect();
    let before = links.len();
    links.retain(|child, _| names.contains_key(child));
    changed |= links.len() != before;
    for link in links.values_mut() {
        let ParentRef::Worktree(parent) = link.parent else {
            continue;
        };
        match names.get(&parent) {
            Some(name) if !link.removed && link.last_name != **name => {
                link.last_name = (*name).clone();
                changed = true;
            }
            None if !link.removed => {
                link.removed = true;
                changed = true;
            }
            _ => {}
        }
    }
    changed |= backfill(ids, links);
    changed
}

/// Where a new worktree goes and the depth the limit admitted it at. Built only by [`place`], so
/// what is recorded is what was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    parent: ParentChoice,
    depth: Depth,
}

impl Placement {
    pub fn parent(&self) -> &ParentChoice {
        &self.parent
    }

    pub fn depth(&self) -> Depth {
        self.depth
    }
}

/// The depth of `dir` (`None` is the project root) among the linked worktrees' `views`.
pub fn depth_of(views: &BTreeMap<String, ParentView>, dir: Option<&str>) -> Depth {
    match dir {
        None => Depth(0),
        Some(dir) => Depth(
            views
                .get(dir)
                .map_or(1, |v| v.parent_depth.saturating_add(1)),
        ),
    }
}

/// Admit a new worktree under `choice` when its depth is at most `max` (spec 2286 FR-004).
/// `None` (the caller's own worktree is unknown) is depth 1 and never refused. A refusal names no
/// worktree yet: [`DepthRefusal::naming`] adds the directory when the caller knows it.
pub fn place(
    choice: Option<ParentChoice>,
    views: &BTreeMap<String, ParentView>,
    max: MaxDepth,
) -> Result<Option<Placement>, DepthRefusal> {
    let Some(parent) = choice else {
        return Ok(None);
    };
    let parent_depth = match &parent {
        ParentChoice::Default => Depth(0),
        ParentChoice::Worktree(dir) => depth_of(views, Some(dir)),
    };
    let depth = Depth(parent_depth.0.saturating_add(1));
    if depth.0 > max.get() {
        return Err(DepthRefusal {
            attempted: depth,
            max,
            target: crate::depth::RefusalTarget::NewWorktree(None),
        });
    }
    Ok(Some(Placement { parent, depth }))
}

/// Record a newly created worktree `dir`: always a fresh id (retiring a stale one of the same
/// name), and a link when `parent` is given. A parent without an id yet is minted one.
pub fn record(ids: &mut Ids, links: &mut Links, dir: &str, placement: Option<&Placement>) {
    let parent = placement.map(Placement::parent);
    let depth = placement.map(|p| p.depth.0);
    retire(ids, links, dir);
    let child = WorktreeId::mint();
    ids.insert(dir.to_string(), child);
    let link = match parent {
        None => return,
        Some(ParentChoice::Default) => ParentLink {
            parent: ParentRef::Default,
            removed: false,
            last_name: DEFAULT_NAME.into(),
            depth,
        },
        Some(ParentChoice::Worktree(name)) if name == dir => return,
        Some(ParentChoice::Worktree(name)) => {
            let id = *ids.entry(name.clone()).or_insert_with(WorktreeId::mint);
            ParentLink {
                parent: ParentRef::Worktree(id),
                removed: false,
                last_name: name.clone(),
                depth,
            }
        }
    };
    links.insert(child, link);
}

/// The worktree `dir` was deleted: its children become removed, its own entries go.
pub fn forget(ids: &mut Ids, links: &mut Links, dir: &str) {
    retire(ids, links, dir);
}

/// Each linked worktree's parent, by the child's directory name.
pub fn views(ids: &Ids, links: &Links) -> BTreeMap<String, ParentView> {
    let parent_depth = |id: &WorktreeId| depth_by_id(ids, links, *id).saturating_sub(1);
    let names: BTreeMap<WorktreeId, &String> = ids.iter().map(|(d, id)| (*id, d)).collect();
    ids.iter()
        .filter_map(|(dir, id)| {
            let link = links.get(id)?;
            let view = match link.parent {
                ParentRef::Default => ParentView {
                    name: DEFAULT_NAME.into(),
                    state: ParentState::Known,
                    root: true,
                    parent_depth: parent_depth(id),
                },
                ParentRef::Worktree(parent) => match names.get(&parent) {
                    Some(name) if !link.removed => ParentView {
                        name: (*name).clone(),
                        state: ParentState::Known,
                        root: false,
                        parent_depth: parent_depth(id),
                    },
                    _ => ParentView {
                        name: link.last_name.clone(),
                        state: ParentState::Removed,
                        root: false,
                        parent_depth: parent_depth(id),
                    },
                },
            };
            Some((dir.clone(), view))
        })
        .collect()
}

/// A caller's parent, as it sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParentSide {
    /// A live parent; `recorded == false` is the implicit `default` of an unparented worktree.
    /// `root` is the project root, else a worktree named `name` (which may be `"default"`).
    Known {
        name: String,
        recorded: bool,
        root: bool,
    },
    /// The parent was removed: no sessions, no siblings.
    Removed { last_name: String },
}

/// A direct child; `implicit` only for an unparented child of `default`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    pub name: String,
    pub implicit: bool,
}

/// Where a worktree stands (spec 1945): its parent, siblings and direct children, by directory
/// name (`default` is `"default"`), sorted by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Neighbourhood {
    pub parent: Option<ParentSide>,
    pub siblings: Vec<String>,
    pub children: Vec<Child>,
}

/// The neighbourhood of `own` (`None` is `default`) among the `live` worktrees, whose recorded
/// links are `views`. A worktree with no recorded link is an implicit child of `default`, for
/// visibility only. An `own` that is not live has an empty neighbourhood.
pub fn neighbourhood(
    live: &BTreeSet<String>,
    views: &BTreeMap<String, ParentView>,
    own: Option<&str>,
) -> Neighbourhood {
    // The live parent of `dir` (`None` is the project root) and whether it was recorded: the
    // recorded one, else the root. `None` when it was removed.
    let parent_of = |dir: &str| match views.get(dir) {
        None => Some((None, false)),
        Some(v) if v.state == ParentState::Known => {
            Some(((!v.root).then_some(v.name.as_str()), true))
        }
        Some(_) => None,
    };
    // A live directory named `default` is not the project root: it has no parent and no siblings,
    // and is nobody's child; a worktree recorded under it is its child.
    let children_of = |parent: Option<&str>| {
        live.iter()
            .filter(|d| d.as_str() != DEFAULT_NAME)
            .filter(|d| parent_of(d).is_some_and(|(p, _)| p == parent))
            .map(|d| Child {
                name: d.clone(),
                implicit: parent.is_none() && parent_of(d).is_some_and(|(_, rec)| !rec),
            })
            .collect()
    };
    let Some(own) = own else {
        return Neighbourhood {
            parent: None,
            siblings: Vec::new(),
            children: children_of(None),
        };
    };
    if !live.contains(own) {
        return Neighbourhood::default();
    }
    if own == DEFAULT_NAME {
        return Neighbourhood {
            children: children_of(Some(own)),
            ..Neighbourhood::default()
        };
    }
    let (parent, siblings) = match parent_of(own) {
        Some((dir, recorded)) => (
            ParentSide::Known {
                name: dir.unwrap_or(DEFAULT_NAME).to_string(),
                recorded,
                root: dir.is_none(),
            },
            live.iter()
                .filter(|d| {
                    d.as_str() != own
                        && d.as_str() != DEFAULT_NAME
                        && parent_of(d).is_some_and(|(p, _)| p == dir)
                })
                .cloned()
                .collect(),
        ),
        None => (
            ParentSide::Removed {
                last_name: views[own].name.clone(),
            },
            Vec::new(),
        ),
    };
    Neighbourhood {
        parent: Some(parent),
        siblings,
        children: children_of(Some(own)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Record `dir` under `choice` as an agent tool does: placed under the hard maximum first.
    fn record_under(ids: &mut Ids, links: &mut Links, dir: &str, choice: ParentChoice) {
        let max = MaxDepth::try_from(i64::from(MaxDepth::HARD_MAX)).unwrap();
        let placement = place(Some(choice), &views(ids, links), max).expect("within the limit");
        record(ids, links, dir, placement.as_ref());
    }

    fn live(dirs: &[&str]) -> BTreeSet<String> {
        dirs.iter().map(|d| d.to_string()).collect()
    }

    fn name_of(views: &BTreeMap<String, ParentView>, dir: &str) -> (String, ParentState) {
        let v = &views[dir];
        (v.name.clone(), v.state)
    }

    #[test]
    fn reconcile_mints_once_and_keeps_ids() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        assert!(reconcile(&mut ids, &mut links, &live(&["a", "b"])));
        let first = ids.clone();
        assert_eq!(first.len(), 2);
        assert!(!reconcile(&mut ids, &mut links, &live(&["a", "b"])));
        assert_eq!(ids, first);
    }

    #[test]
    fn a_vanished_parent_tombstones_its_children_and_a_same_name_worktree_adopts_none() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        reconcile(&mut ids, &mut links, &live(&["w"]));
        record_under(
            &mut ids,
            &mut links,
            "c",
            ParentChoice::Worktree("w".into()),
        );
        assert_eq!(name_of(&views(&ids, &links), "c").1, ParentState::Known);

        assert!(reconcile(&mut ids, &mut links, &live(&["c"])));
        assert_eq!(
            name_of(&views(&ids, &links), "c"),
            ("w".to_string(), ParentState::Removed)
        );
        reconcile(&mut ids, &mut links, &live(&["c", "w"]));
        assert_eq!(
            name_of(&views(&ids, &links), "c"),
            ("w".to_string(), ParentState::Removed),
            "a new worktree named like the old parent is not its parent"
        );
    }

    #[test]
    fn default_links_are_never_removed() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        record_under(&mut ids, &mut links, "c", ParentChoice::Default);
        reconcile(&mut ids, &mut links, &live(&["c", "x"]));
        reconcile(&mut ids, &mut links, &live(&["c"]));
        assert_eq!(
            name_of(&views(&ids, &links), "c"),
            ("default".to_string(), ParentState::Known)
        );
    }

    #[test]
    fn forgetting_a_child_drops_its_entries_and_a_parent_tombstones() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        reconcile(&mut ids, &mut links, &live(&["w"]));
        record_under(
            &mut ids,
            &mut links,
            "c",
            ParentChoice::Worktree("w".into()),
        );
        forget(&mut ids, &mut links, "c");
        assert!(!ids.contains_key("c") && links.is_empty());
        record_under(
            &mut ids,
            &mut links,
            "d",
            ParentChoice::Worktree("w".into()),
        );
        forget(&mut ids, &mut links, "w");
        assert_eq!(name_of(&views(&ids, &links), "d").1, ParentState::Removed);
        let child = ids["d"];
        assert!(
            links[&child].removed,
            "the persisted link is flagged, not only reported through the missing id"
        );
    }

    #[test]
    fn recording_over_a_stale_id_replaces_it_and_tombstones_its_children() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        reconcile(&mut ids, &mut links, &live(&["w"]));
        record_under(
            &mut ids,
            &mut links,
            "c",
            ParentChoice::Worktree("w".into()),
        );
        let stale = ids["w"];
        record(&mut ids, &mut links, "w", None);
        assert_ne!(ids["w"], stale);
        assert_eq!(name_of(&views(&ids, &links), "c").1, ParentState::Removed);
    }

    fn view(name: &str, state: ParentState) -> ParentView {
        ParentView {
            name: name.into(),
            state,
            root: false,
            parent_depth: 0,
        }
    }

    /// A link to the project root.
    fn root() -> ParentView {
        ParentView {
            root: true,
            ..known("default")
        }
    }

    fn known(name: &str) -> ParentView {
        view(name, ParentState::Known)
    }

    fn views_of(pairs: &[(&str, ParentView)]) -> BTreeMap<String, ParentView> {
        pairs
            .iter()
            .map(|(d, v)| (d.to_string(), v.clone()))
            .collect()
    }

    fn child(name: &str, implicit: bool) -> Child {
        Child {
            name: name.into(),
            implicit,
        }
    }

    #[test]
    fn an_unparented_worktree_has_the_implicit_default_parent_and_unparented_siblings() {
        let n = neighbourhood(
            &live(&["a", "b", "c"]),
            &views_of(&[("c", known("a"))]),
            Some("a"),
        );
        assert_eq!(
            n.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: false,
                root: true
            })
        );
        assert_eq!(n.siblings, ["b"]);
        assert_eq!(n.children, [child("c", false)]);
    }

    #[test]
    fn siblings_are_mutual_between_a_recorded_and_an_implicit_default_parent() {
        let v = views_of(&[("d", root())]);
        let l = live(&["a", "b", "d"]);
        let from_d = neighbourhood(&l, &v, Some("d"));
        assert_eq!(
            from_d.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: true,
                root: true
            })
        );
        assert_eq!(from_d.siblings, ["a", "b"]);
        assert!(from_d.children.is_empty());
        assert_eq!(neighbourhood(&l, &v, Some("a")).siblings, ["b", "d"]);
    }

    #[test]
    fn a_removed_parent_leaves_no_siblings() {
        let v = views_of(&[
            ("c", view("gone", ParentState::Removed)),
            ("e", view("gone", ParentState::Removed)),
        ]);
        let n = neighbourhood(&live(&["c", "e"]), &v, Some("c"));
        assert_eq!(
            n.parent,
            Some(ParentSide::Removed {
                last_name: "gone".into()
            })
        );
        assert!(n.siblings.is_empty() && n.children.is_empty());
    }

    #[test]
    fn default_has_recorded_and_implicit_children_but_not_grandchildren_or_removed_ones() {
        let v = views_of(&[
            ("d", root()),
            ("c", known("a")),
            ("r", view("gone", ParentState::Removed)),
        ]);
        let n = neighbourhood(&live(&["a", "c", "d", "r"]), &v, None);
        assert_eq!(n.parent, None);
        assert!(n.siblings.is_empty());
        assert_eq!(n.children, [child("a", true), child("d", false)]);
    }

    #[test]
    fn a_worktree_that_is_not_live_has_an_empty_neighbourhood() {
        let n = neighbourhood(&live(&["a"]), &BTreeMap::new(), Some("ghost"));
        assert_eq!(n, Neighbourhood::default());
    }

    #[test]
    fn a_live_directory_named_default_is_not_the_project_root() {
        let l = live(&["a", "default"]);
        let own = neighbourhood(&l, &BTreeMap::new(), Some("default"));
        assert_eq!(own, Neighbourhood::default());
        let a = neighbourhood(&l, &BTreeMap::new(), Some("a"));
        assert!(a.siblings.is_empty(), "{a:?}");
        let root = neighbourhood(&l, &BTreeMap::new(), None);
        assert_eq!(root.children, [child("a", true)]);
    }

    #[test]
    fn a_worktree_recorded_under_a_directory_named_default_is_its_child_not_the_roots() {
        let l = live(&["a", "default", "k"]);
        let v = views_of(&[("k", known("default"))]);
        let k = neighbourhood(&l, &v, Some("k"));
        assert_eq!(
            k.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: true,
                root: false
            })
        );
        assert!(
            k.siblings.is_empty(),
            "the root's children are not siblings: {k:?}"
        );
        let dir = neighbourhood(&l, &v, Some("default"));
        assert_eq!(dir.parent, None);
        assert_eq!(dir.children, [child("k", false)]);
        let root = neighbourhood(&l, &v, None);
        assert_eq!(root.children, [child("a", true)]);
        assert!(neighbourhood(&l, &v, Some("a")).siblings.is_empty());
    }

    /// #2174 T035 (FR-022): only a live worktree parent has a directory the wire may carry; the
    /// root, a removed parent and one whose id names no worktree any more have none.
    #[test]
    fn worktree_parent_live_dir_is_only_a_known_worktree() {
        assert_eq!(known("feature-auth").live_dir(), Some("feature-auth"));
        assert_eq!(root().live_dir(), None);
        assert_eq!(view("gone", ParentState::Removed).live_dir(), None);

        let (mut ids, mut links) = (Ids::new(), Links::new());
        record_under(
            &mut ids,
            &mut links,
            "c",
            ParentChoice::Worktree("p".into()),
        );
        ids.remove("p");
        let unknown = &views(&ids, &links)["c"];
        assert_eq!(unknown.live_dir(), None, "{unknown:?}");
    }

    /// #2174 T035: `wire` is today's label and the live directory, from one view.
    #[test]
    fn worktree_parent_wire_is_the_label_and_the_live_dir() {
        let display = |dir: &str| format!("<{dir}>");
        for v in [
            known("feature-auth"),
            root(),
            view("gone", ParentState::Removed),
        ] {
            assert_eq!(
                v.wire(display),
                (v.label(display), v.live_dir().map(str::to_owned)),
                "{v:?}"
            );
        }
        let (label, dir) = known("feature-auth").wire(display);
        assert_eq!(
            (label.name.as_str(), dir.as_deref()),
            ("<feature-auth>", Some("feature-auth"))
        );
    }

    // Spec 2286 M1: depth along the parent chain.

    fn max(n: i64) -> MaxDepth {
        MaxDepth::try_from(n).unwrap()
    }

    fn worktree(name: &str) -> ParentChoice {
        ParentChoice::Worktree(name.into())
    }

    /// `default` → a → b → c, each recorded by an agent tool.
    fn chain() -> (Ids, Links) {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        record_under(&mut ids, &mut links, "a", ParentChoice::Default);
        record_under(&mut ids, &mut links, "b", worktree("a"));
        record_under(&mut ids, &mut links, "c", worktree("b"));
        (ids, links)
    }

    /// A link as an older build wrote it, or with a stored `depth`; returns the child's id.
    fn linked(ids: &mut Ids, links: &mut Links, dir: &str, parent: ParentRef, depth: Option<u8>) {
        let id = *ids.entry(dir.to_string()).or_insert_with(WorktreeId::mint);
        links.insert(
            id,
            ParentLink {
                parent,
                removed: false,
                last_name: String::new(),
                depth,
            },
        );
    }

    fn parent_ref(ids: &Ids, dir: &str) -> ParentRef {
        ParentRef::Worktree(ids[dir])
    }

    fn depths(ids: &Ids, links: &Links, dirs: &[&str]) -> Vec<u8> {
        let v = views(ids, links);
        dirs.iter().map(|d| depth_of(&v, Some(d)).0).collect()
    }

    #[test]
    fn depth_is_zero_at_the_root_one_unlinked_and_parent_plus_one_along_a_chain() {
        let (mut ids, mut links) = chain();
        reconcile(
            &mut ids,
            &mut links,
            &live(&["a", "b", "c", "solo", "default"]),
        );
        assert_eq!(
            depth_of(&views(&ids, &links), None),
            Depth(0),
            "default is depth 0"
        );
        assert_eq!(
            depths(&ids, &links, &["solo", "default", "a", "b", "c"]),
            [1, 1, 1, 2, 3],
            "unlinked worktrees (a directory named default too) are 1, a chain counts up"
        );
    }

    #[test]
    fn a_stored_depth_wins_over_derivation() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(&mut ids, &mut links, "x", ParentRef::Default, Some(3));
        assert_eq!(
            depths(&ids, &links, &["x"]),
            [3],
            "the stored depth is the depth"
        );
    }

    #[test]
    fn a_legacy_link_whose_parent_was_removed_derives_two() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(
            &mut ids,
            &mut links,
            "c",
            ParentRef::Worktree(WorktreeId::mint()),
            None,
        );
        assert_eq!(
            depths(&ids, &links, &["c"]),
            [2],
            "a removed parent counts as depth 1"
        );
    }

    #[test]
    fn removing_an_ancestor_leaves_the_stored_depths_unchanged() {
        let (mut ids, mut links) = chain();
        reconcile(&mut ids, &mut links, &live(&["b", "c"]));
        assert_eq!(
            depths(&ids, &links, &["b", "c"]),
            [2, 3],
            "after a is removed"
        );
        reconcile(&mut ids, &mut links, &live(&["c", "b2"]));
        assert_eq!(depths(&ids, &links, &["c"]), [3], "after b is renamed away");
    }

    #[test]
    fn a_views_parent_depth_is_the_parents_depth() {
        let (mut ids, mut links) = chain();
        let v = views(&ids, &links);
        assert_eq!(
            (v["a"].parent_depth, v["c"].parent_depth),
            (0, 2),
            "root and live parent"
        );
        reconcile(&mut ids, &mut links, &live(&["a", "c"]));
        assert_eq!(
            views(&ids, &links)["c"].parent_depth,
            2,
            "removed: stored − 1"
        );
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(
            &mut ids,
            &mut links,
            "x",
            ParentRef::Worktree(WorktreeId::mint()),
            None,
        );
        links.values_mut().for_each(|l| l.removed = true);
        assert_eq!(
            views(&ids, &links)["x"].parent_depth,
            1,
            "removed, nothing stored"
        );
    }

    #[test]
    fn reconcile_backfills_every_link_without_a_depth() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(&mut ids, &mut links, "a", ParentRef::Default, None);
        let a = parent_ref(&ids, "a");
        linked(&mut ids, &mut links, "b", a, None);
        assert!(
            reconcile(&mut ids, &mut links, &live(&["a", "b"])),
            "a backfill is a change"
        );
        let stored: Vec<_> = ["a", "b"].iter().map(|d| links[&ids[*d]].depth).collect();
        assert_eq!(stored, [Some(1), Some(2)], "derived depths are stored");
    }

    #[test]
    fn forgetting_a_parent_before_the_first_refresh_keeps_the_descendants_depths() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(&mut ids, &mut links, "a", ParentRef::Default, None);
        for (child, parent) in [("b", "a"), ("c", "b"), ("d", "c")] {
            let p = parent_ref(&ids, parent);
            linked(&mut ids, &mut links, child, p, None);
        }
        forget(&mut ids, &mut links, "b");
        assert_eq!(
            depths(&ids, &links, &["c", "d"]),
            [3, 4],
            "backfilled before b went"
        );
    }

    #[test]
    fn no_known_parent_is_never_refused() {
        assert_eq!(
            place(None, &BTreeMap::new(), max(1)),
            Ok(None),
            "depth 1, any maximum"
        );
    }

    #[test]
    fn place_admits_up_to_the_maximum_and_refuses_one_beyond() {
        let (ids, links) = chain();
        let v = views(&ids, &links);
        let admitted = place(Some(worktree("b")), &v, max(3)).unwrap().unwrap();
        assert_eq!(
            admitted.depth(),
            Depth(3),
            "parent depth 2 + 1 == max is admitted"
        );
        let refused = place(Some(worktree("c")), &v, max(3)).unwrap_err();
        assert_eq!(
            (refused.attempted, refused.max),
            (Depth(4), max(3)),
            "parent depth 3 + 1 > max is refused with the attempted depth"
        );
        let top = place(Some(ParentChoice::Default), &v, max(1))
            .unwrap()
            .unwrap();
        assert_eq!(
            top.depth(),
            Depth(1),
            "default's child is depth 1 under max 1"
        );
    }

    #[test]
    fn record_stores_the_placed_depth_and_still_refuses_self_parenting() {
        let (mut ids, mut links) = chain();
        assert_eq!(
            links[&ids["c"]].depth,
            Some(3),
            "the admitted depth is on the link"
        );
        let own = place(Some(worktree("x")), &views(&ids, &links), max(4)).unwrap();
        record(&mut ids, &mut links, "x", own.as_ref());
        assert!(
            !links.contains_key(&ids["x"]),
            "a worktree is never its own parent"
        );
    }
}
