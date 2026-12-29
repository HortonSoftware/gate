//! What stands in the place, as text with one line an instance (`gate world tree`).
//!
//! ```text
//! -- what stands in the place, written by gate world tree
//! StarterPlayer Credits=500
//! Workspace :Gravity=60
//!   Harbour Model #Dock @-20,3,-10 Reach=90
//!     Lamp Part @-20,8,2 :Orientation=0,90,0 :Size=1,6,1
//!       Glow PointLight :Range=24
//!     -- 96 more
//! ```
//!
//! It is read off the files of the worktree: the units, and what the project file says itself (not
//! what a `$path` maps: that is code and built output, and gives a node no more than its class). No
//! Studio, no serve, no git. Test tools read this text, so its form is fixed (`docs/agents.md`, "The
//! place as text", has it whole): `Name Class`, `#Tag`, `@x,y,z`, `:Property=value`,
//! `Attribute=value`, two spaces for each step down, `--` for a comment.
//!
//! A place has thousands of parts, and a person wants to read this in a minute. So an instance gets a
//! line only for a reason ([`QUIET`], [`LOUD`], [`reasons`]), a property only when it matters ([`ONLY`],
//! [`NEVER`]) and isn't its class's default, and what has no line is counted where it stands.

use super::accessory::mul;
use super::files::{split_path, UnitDecl, World};
use super::text::enum_of;
use super::tree::{db, Tree};
use super::{value, GATE_ID, GATE_UNIT};
use crate::{project, props};
use rbx_dom_weak::types::{CFrame, Matrix3, Variant, VariantType, Vector3};
use rbx_reflection::{ClassDescriptor, DataType, PropertyDescriptor, PropertyKind, Scriptability};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Classes that are only a shape, a look or a holder, each with everything that is a kind of it:
/// what they are is no reason for a line. Going up from an instance's own class, the nearest one
/// named here or in [`LOUD`] decides. A class that meets neither gets a line, so one that is new to
/// Roblox, or that nobody thought of here, shows up instead of being only counted.
const QUIET: &[&str] = &[
    // holders
    "Folder",
    "Model",
    "StarterPlayerScripts",
    // shapes
    "BasePart",
    "DataModelMesh",
    "BaseWrap",
    // what lies on them
    "FaceInstance",
    "SurfaceAppearance",
    "MaterialVariant",
    "TerrainDetail",
    "WrapTextureTransfer",
    "Highlight",
    "GuiBase3d",
    // what only holds two things together
    "JointInstance",
    "WeldConstraint",
    "RigidConstraint",
    "AnimationConstraint",
    "NoCollisionConstraint",
    "Wire",
    // the air, and what is drawn in it
    "Atmosphere",
    "Sky",
    "Clouds",
    "PostEffect",
    "Beam",
    "Trail",
    "Camera",
    // screens and signs: a text or a button on one has a line, and brings the lines above it along
    "LayerCollector",
    "Frame",
    "CanvasGroup",
    "ImageLabel",
    "ScrollingFrame",
    "ViewportFrame",
    "Path2D",
    "UIBase",
    "StyleBase",
    "StyleDerive",
    "StyleLink",
    "StyleQuery",
    // how a body looks, and how it moves
    "Accoutrement",
    "CharacterAppearance",
    "HumanoidDescription",
    "AccessoryDescription",
    "BodyPartDescription",
    "MakeupDescription",
    "HumanoidRigDescription",
    "DigitsRigDescription",
    "FaceControls",
    "Bone",
    "Animator",
    "Animation",
    "AnimationClip",
    "AnimationRigData",
    "Keyframe",
    "KeyframeMarker",
    "PoseBase",
    "FloatCurve",
    "Vector3Curve",
    "RotationCurve",
    "EulerRotationCurve",
    "MarkerCurve",
    "ValueCurve",
    "CompositeValueCurve",
    // Studio's own
    "PackageLink",
];

/// Kinds of [`QUIET`] classes that do something all the same: a seat is a part that one sits on.
const LOUD: &[&str] = &["Workspace", "BackpackItem", "ProceduralModel", "Seat", "VehicleSeat", "SkateboardPlatform", "SpawnLocation", "FlagStand", "AdGui", "UIDragDetector"];

/// Of what these classes declare, only these properties matter to what a thing does or where it is.
/// Of what a [`QUIET`] class declares, and that isn't named here, none does. Everything else a class
/// declares does, but for [`NEVER`].
const ONLY: &[(&str, &[&str])] = &[
    ("Instance", &[]),
    ("PVInstance", &[]),
    ("BasePart", &["CanCollide", "Size"]),
    ("Model", &["ModelStreamingMode"]),
    ("Attachment", &[]),
    ("GuiBase2d", &[]),
    ("GuiObject", &["Visible"]),
    ("GuiButton", &[]),
    ("ImageButton", &[]),
    ("LayerCollector", &["Enabled"]),
    ("SurfaceGuiBase", &["Face"]),
    ("TextLabel", &["Text"]),
    ("TextButton", &["Text"]),
    ("TextBox", &["PlaceholderText", "Text", "TextEditable"]),
    ("Light", &["Enabled"]),
    ("ParticleEmitter", &["Enabled"]),
    ("Fire", &["Enabled"]),
    ("Smoke", &["Enabled"]),
    ("Sparkles", &["Enabled"]),
    ("Sound", &["Looped", "PlayOnRemove", "Playing", "RollOffMaxDistance"]),
    ("Constraint", &["Enabled"]),
    ("Lighting", &[]),
    ("MaterialService", &[]),
];

/// Properties that are a look, bookkeeping or long, whichever class declares them.
const NEVER: &[&str] = &["AutoLocalize", "Coils", "CollisionGroups", "Contents", "PlaybackSpeed", "Radius", "RotationAxisVisible", "Source", "Thickness", "Volume"];

/// Attributes that gate puts on instances, and the two that its geometry lint has people put on
/// parts. By their whole names: a game may call one `GateOpen`.
const MARKS: &[&str] = &[
    GATE_ID,
    GATE_UNIT,
    crate::models::GATE_MODEL,
    crate::models::GATE_TABLE,
    props::STAMP_ATTR,
    "GateFolder",
    "GateHash",
    "GateLand",
    "IntentionalFloat",
    "IntentionalOverlap",
];

/// What Roblox puts into a body (a model with a Humanoid) to scale it by, several to each limb. By
/// their names, since a game keeps values of its own in a body.
const SCALES: &[&str] =
    &["AvatarPartScaleType", "BodyDepthScale", "BodyHeightScale", "BodyProportionScale", "BodyTypeScale", "BodyWidthScale", "HeadScale", "OriginalPosition", "OriginalSize"];

/// A text with more characters isn't written, only named.
const LONG_TEXT: usize = 1000;

/// The place as text.
pub struct Outline {
    /// The units it was read from, in the order of `units.json`.
    pub units: Vec<String>,
    /// Instances with a line of their own.
    pub lines: usize,
    /// Instances that are only counted.
    pub left_out: usize,
    pub text: String,
}

/// Reads the worktree's files. `ids`: only these units, with the names above them. `all`: a line for
/// every instance.
pub fn read(project_file: &Path, ids: &[String], all: bool) -> Result<Outline, String> {
    let world = World::find(project_file)?;
    let file = project_file.display();
    let text = std::fs::read_to_string(project_file).map_err(|e| format!("read {file}: {e}"))?;
    let project: ProjectFile = serde_json::from_str(&text).map_err(|e| format!("{file} isn't a project gate can read: {e}; fix it there"))?;
    // a slip in its name, or a file that is gone, would read as a place with nothing in it
    if !world.dir.is_dir() {
        return Err(format!(
            "{file}: the folder that gate.world names, {}, isn't there. Fix the name, or take the folder from main. A new game gets it with its first gate world add <path> (e.g. Workspace.Map.Harbor); one without units yet keeps a units.json with [] in it there",
            world.dir.display()
        ));
    }
    let declared = world.load_units()?;
    if !world.units_file().exists() && world.has_unit_files() {
        return Err(format!("{} is missing, but its units' files are there: take it from main, or declare each unit again (gate world add <path>)", world.units_file().display()));
    }
    if let Some(id) = ids.iter().find(|id| !declared.iter().any(|u| u.id == **id)) {
        let known: Vec<&str> = declared.iter().map(|u| u.id.as_str()).collect();
        let units = world.units_file();
        return Err(if known.is_empty() {
            format!("no unit {id}: {} declares none yet. Add one with gate world add <path> (e.g. Workspace.Map.Harbor)", units.display())
        } else {
            format!("no unit {id} in {}. It has: {}", units.display(), known.join(", "))
        });
    }
    let mut place = Place { project_file: project_file.into(), items: vec![] };
    if ids.is_empty() {
        place.project(&project.tree).map_err(|e| format!("{file}: {e}; fix it there"))?;
    }
    let mut units = vec![];
    for u in declared.iter().filter(|u| ids.is_empty() || ids.contains(&u.id)) {
        let f = world.unit_file(&u.id);
        let again = format!("pull it again (gate world pull {}) or take the file from main", u.id);
        let bytes = std::fs::read(&f).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => format!("unit {}: {} is missing; {again}, or take the unit out of {}", u.id, f.display(), world.units_file().display()),
            _ => format!("unit {}: read {}: {e}", u.id, f.display()),
        })?;
        let tree = Tree::read(&bytes).map_err(|e| format!("unit {}: {} can't be read: {e}; {again}", u.id, f.display()))?;
        place.unit(u, &tree, &project.tree)?;
        units.push(u.id.clone());
    }
    let mut head = String::from("-- what stands in the place, written by gate world tree");
    for word in all.then_some("--all").into_iter().chain(units.iter().map(String::as_str).filter(|_| !ids.is_empty())) {
        head.push(' ');
        head.push_str(word);
    }
    head.push('\n');
    if declared.is_empty() {
        head.push_str("-- no units yet\n");
    }
    if ids.is_empty() {
        match super::terrain::Files::of(&world.dir).load_decl()?.boxes().len() {
            0 => {}
            1 => head.push_str("-- 1 box of terrain\n"),
            n => head.push_str(&format!("-- {n} boxes of terrain\n")),
        }
    }
    Ok(place.write(head, units, all))
}

// ---- the project file ----

#[derive(serde::Deserialize)]
struct ProjectFile {
    tree: ProjectNode,
}

/// A node of the project file's tree, its children in the file's order (`serde_json::Value` would
/// sort them).
#[derive(Default)]
struct ProjectNode {
    class: Option<String>,
    /// Its `$path`, from the project file's folder.
    path: Option<String>,
    properties: Map<String, Value>,
    attributes: Map<String, Value>,
    children: Vec<(String, ProjectNode)>,
}

impl<'de> Deserialize<'de> for ProjectNode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ProjectNode, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = ProjectNode;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a node of the tree (an object)")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ProjectNode, A::Error> {
                let mut n = ProjectNode::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "$className" => n.class = Some(map.next_value()?),
                        "$properties" => n.properties = map.next_value()?,
                        "$attributes" => n.attributes = map.next_value()?,
                        "$path" => {
                            let v: Value = map.next_value()?;
                            n.path = v.as_str().or_else(|| v.get("optional")?.as_str()).map(String::from);
                        }
                        k if k.starts_with('$') => {
                            map.next_value::<IgnoredAny>()?;
                        }
                        _ => n.children.push((key, map.next_value()?)),
                    }
                }
                Ok(n)
            }
        }
        d.deserialize_map(Reader)
    }
}

impl ProjectNode {
    /// Whether the project file says something of it itself. A `$path` doesn't, nor does a holder that
    /// is only there for one.
    fn says(&self) -> bool {
        let itself = || self.path.is_none() && (self.children.is_empty() || self.class.as_deref().is_some_and(does_something));
        !self.properties.is_empty() || !self.attributes.is_empty() || self.children.iter().any(|(_, c)| c.says()) || itself()
    }
}

// ---- the instances ----

/// One instance on its way to a line.
#[derive(Default)]
struct Item {
    name: String,
    class: String,
    parent: Option<usize>,
    children: Vec<usize>,
    tags: Vec<String>,
    at: Option<[f64; 3]>,
    /// `:Orientation`, in degrees.
    turned: [f64; 3],
    /// `:Name=value`, then `Name=value`, each sorted by name.
    props: Vec<(String, String)>,
    attrs: Vec<(String, String)>,
    /// What this form has no way to write, in words.
    unsaid: Vec<String>,
    /// It gets a line for what it is itself, whatever it holds.
    line: bool,
    /// It stands in a unit's file: no other unit can be inside it.
    unit: bool,
}

impl Item {
    fn attribute(&mut self, name: &str, v: &Variant) {
        if MARKS.contains(&name) || name.starts_with("RBX") {
            return;
        }
        match (too_long(v), say(v, None)) {
            (Some(n), _) => self.unsaid.push(format!("{name} ({n} characters)")),
            (None, Some(t)) => self.attrs.push((name.into(), t)),
            (None, None) => self.unsaid.push(format!("{name} ({:?})", v.ty())),
        }
    }

    /// A property that matters: written unless it is its class's default. `size`: of a part, which is
    /// written always, since nobody knows by heart how big a new part is.
    fn property(&mut self, name: &str, v: &Variant, size: bool) {
        let enum_name = enum_of(&self.class, name);
        // without a default nobody can tell whether it says anything
        let default = db().classes.get(self.class.as_str()).and_then(|c| db().find_default_property(c, name));
        let Some(t) = (if size { say_size(v) } else { say(v, enum_name) }) else {
            if default.is_some_and(|d| d != v) {
                // `MaxForce` is often a number without end
                let what = if let Variant::Float32(n) = v { n.to_string() } else { format!("{:?}", v.ty()) };
                self.unsaid.push(format!(":{name} ({what})"));
            }
            return;
        };
        if !size && default.is_none_or(|d| say(d, enum_name).as_ref() == Some(&t)) {
            return;
        }
        match too_long(v) {
            Some(n) => self.unsaid.push(format!(":{name} ({n} characters)")),
            None => self.props.push((name.into(), t)),
        }
    }

    fn header(&self) -> String {
        let mut out = plain(&self.name);
        if self.parent.is_some() || self.name != self.class {
            out.push(' ');
            out.push_str(&self.class);
        }
        for t in &self.tags {
            out.push_str(&format!(" #{}", plain(t)));
        }
        if let Some([x, y, z]) = self.at {
            out.push_str(&format!(" @{x},{y},{z}"));
        }
        if self.turned != [0.0; 3] {
            let [x, y, z] = self.turned;
            out.push_str(&format!(" :Orientation={x},{y},{z}"));
        }
        for (k, v) in &self.props {
            out.push_str(&format!(" :{k}={v}"));
        }
        for (k, v) in &self.attrs {
            out.push_str(&format!(" {k}={v}"));
        }
        out
    }
}

/// Every instance, parents before their children, so an index is also an order to work in.
#[derive(Default)]
struct Place {
    project_file: PathBuf,
    items: Vec<Item>,
}

/// The class of a node whose `$path` leads to nothing yet: every instance is one, so it claims nothing.
const UNKNOWN: &str = "Instance";

impl Place {
    fn add(&mut self, parent: Option<usize>, item: Item) -> usize {
        let i = self.items.len();
        self.items.push(Item { parent, ..item });
        if let Some(p) = parent {
            self.items[p].children.push(i);
        }
        i
    }

    // ---- what the project file says ----

    fn project(&mut self, tree: &ProjectNode) -> Result<(), String> {
        for (name, node) in &tree.children {
            self.node(None, name, node, name)?;
        }
        Ok(())
    }

    /// The instance of the project's node at a name. Its class is the one that `crate::project` has: at
    /// the top the service of that name, below it what the file or folder behind its `$path` is, or what
    /// it says, else a Folder.
    fn instance(&self, node: Option<&ProjectNode>, name: &str, top: bool) -> Item {
        let mut item = Item { name: name.into(), ..Item::default() };
        let said = node.and_then(|n| n.class.as_deref());
        let Some(path) = node.and_then(|n| n.path.as_deref()).filter(|_| !top) else {
            item.class = said.unwrap_or(if top { name } else { "Folder" }).into();
            return item;
        };
        item.class = project::class_behind(&self.project_file, name, path, said).unwrap_or_else(|| said.unwrap_or(UNKNOWN).into());
        if item.class == UNKNOWN {
            let why = if self.project_file.with_file_name(path).exists() { "gives none" } else { "isn't there" };
            item.unsaid.push(format!("its class ({path} {why})"));
        }
        item
    }

    fn node(&mut self, parent: Option<usize>, name: &str, node: &ProjectNode, path: &str) -> Result<(), String> {
        if !node.says() {
            return Ok(());
        }
        let mut item = self.instance(Some(node), name, parent.is_none());
        for (key, v) in &node.properties {
            let wrong = |e: String| format!("{path}: {e}");
            match key.as_str() {
                "Attributes" => {
                    let inner = v.get("Attributes").unwrap_or(v).as_object().ok_or_else(|| wrong(format!("Attributes must be an object, got {v}")))?;
                    for (a, av) in inner {
                        let (_, tagged) = props::attribute(a, av).map_err(wrong)?;
                        item.stated(a, &tagged);
                    }
                }
                "Tags" => {
                    let (_, tagged) = props::property(&item.class, key, v).map_err(wrong)?;
                    item.tags = tagged["v"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
                }
                _ => {
                    let Err(e) = item.given(key, v) else { continue };
                    if node.path.is_none() || parent.is_none() {
                        return Err(wrong(e));
                    }
                    // a file says which class it is, and that one may not be built yet, or be older than
                    // the project file: the project file has nothing to fix then
                    item.unsaid.push(if item.class == UNKNOWN { format!(":{key}") } else { format!(":{key} ({e})") });
                }
            }
        }
        for (a, av) in &node.attributes {
            let (_, tagged) = props::attribute(a, av).map_err(|e| format!("{path}: {e}"))?;
            item.stated(a, &tagged);
        }
        item.attrs.sort();
        item.props.sort();
        let alone = parent.is_none_or(|p| self.items[p].parent.is_none() || ["Folder", UNKNOWN].contains(&self.items[p].class.as_str()));
        item.line = item.tagged() || does_something(&item.class) || (is_part(&item.class) && alone);
        let i = self.add(parent, item);
        for (name, child) in &node.children {
            self.node(Some(i), name, child, &format!("{path}.{name}"))?;
        }
        Ok(())
    }

    // ---- the units ----

    /// The instance at `names`, made when nothing is there yet.
    fn parents(&mut self, names: &[String], tree: &ProjectNode) -> Option<usize> {
        let mut at: Option<usize> = None;
        let mut node = Some(tree);
        for name in names {
            node = node.and_then(|n| n.children.iter().find(|(k, _)| k == name)).map(|(_, n)| n);
            let there = self.items.iter().position(|x| x.parent == at && !x.unit && x.name == *name);
            at = Some(there.unwrap_or_else(|| {
                let item = self.instance(node, name, at.is_none());
                self.add(at, item)
            }));
        }
        at
    }

    fn unit(&mut self, decl: &UnitDecl, tree: &Tree, project: &ProjectNode) -> Result<(), String> {
        let names = split_path(&decl.path).map_err(|e| format!("unit {}: {e}", decl.id))?;
        let (root, above) = names.split_last().expect("a unit path has names");
        let parent = self.parents(above, project);
        let places = places(tree);
        let reasons = reasons(tree);
        let mut index: Vec<usize> = Vec::with_capacity(tree.nodes.len());
        for (i, n) in tree.nodes.iter().enumerate() {
            if n.derived {
                // what Studio grows by itself; its children are derived too
                index.push(usize::MAX);
                continue;
            }
            let mut item = Item { name: if i == 0 { root.clone() } else { n.name.clone() }, class: n.class.clone(), unit: true, ..Item::default() };
            item.tags = n.tags.iter().filter(|t| *t != GATE_UNIT).cloned().collect();
            for (k, v) in &n.attrs {
                item.attribute(k, v);
            }
            let part = is_part(&n.class);
            for (k, v) in &n.props {
                // one that no script can read is the engine's own
                if declared(&n.class, k).is_some_and(|(owner, p)| !matches!(p.scriptability, Scriptability::None) && matters(owner, p)) {
                    item.property(k, v, part && k == "Size");
                }
            }
            if let Some(c) = &places[i] {
                (item.at, item.turned) = (Some(spot(c)), degrees(&c.orientation));
            }
            item.line = i == 0 || item.tagged() || reasons[i];
            let above = n.parent.map_or(parent, |p| Some(index[p]));
            index.push(self.add(above, item));
        }
        Ok(())
    }

    // ---- the text ----

    fn write(&self, head: String, units: Vec<String>, all: bool) -> Outline {
        // a service is always there: it gets a line only when it says or holds something
        let bare = |x: &Item| x.parent.is_none() && !x.tagged() && x.props.is_empty() && x.children.is_empty();
        let mut shown: Vec<bool> = self.items.iter().map(|x| (all || x.line) && !bare(x)).collect();
        let mut total = vec![1usize; self.items.len()];
        // from the leaves up: what holds a line gets one, and how many instances stand below
        for (i, x) in self.items.iter().enumerate().rev() {
            if let Some(p) = x.parent {
                total[p] += total[i];
                shown[p] |= shown[i] || self.items[p].parent.is_none();
            }
        }
        let mut out = Outline { units, lines: 0, left_out: 0, text: head };
        for i in (0..self.items.len()).filter(|i| self.items[*i].parent.is_none() && shown[*i]) {
            self.lines(i, 0, &shown, &total, &mut out);
        }
        out
    }

    fn lines(&self, i: usize, depth: usize, shown: &[bool], total: &[usize], out: &mut Outline) {
        let x = &self.items[i];
        out.lines += 1;
        out.text.push_str(&format!("{}{}\n", "  ".repeat(depth), x.header()));
        let deeper = "  ".repeat(depth + 1);
        if !x.unsaid.is_empty() {
            out.text.push_str(&format!("{deeper}-- not in this text: {}\n", x.unsaid.join(", ")));
        }
        let mut more = 0;
        for &c in &x.children {
            if shown[c] {
                self.lines(c, depth + 1, shown, total, out);
            } else {
                more += total[c];
            }
        }
        if more > 0 {
            out.left_out += more;
            out.text.push_str(&format!("{deeper}-- {more} more\n"));
        }
    }
}

impl Item {
    /// Somebody marked it: a tag or an attribute.
    fn tagged(&self) -> bool {
        !self.tags.is_empty() || !self.attrs.is_empty() || !self.unsaid.is_empty()
    }

    /// An attribute from the project file.
    fn stated(&mut self, name: &str, tagged: &Value) {
        if let Some(v) = value::decode(tagged, None, &|_| None) {
            self.attribute(name, &v);
        }
    }

    /// A property from the project file.
    fn given(&mut self, key: &str, v: &Value) -> Result<(), String> {
        let part = is_part(&self.class);
        if part && matches!(key, "CFrame" | "Position" | "Orientation") {
            let (_, tagged) = props::stated(&self.class, key, v)?;
            match value::decode(&tagged, None, &|_| None) {
                Some(Variant::CFrame(c)) => (self.at, self.turned) = (Some(spot(&c)), degrees(&c.orientation)),
                Some(Variant::Vector3(p)) if key == "Position" => self.at = Some(three(&p, 3)),
                Some(Variant::Vector3(p)) => self.turned = three(&p, 2),
                _ => {}
            }
            return Ok(());
        }
        // a look with a value that gate can't read is no reason to stop here
        let known = declared(&self.class, key);
        if known.is_some_and(|(owner, p)| !matters(owner, p)) {
            return Ok(());
        }
        let (key, tagged) = props::stated(&self.class, key, v)?;
        let like = match known.map(|(_, p)| &p.data_type) {
            Some(DataType::Value(VariantType::Float32)) => Variant::Float32(0.0),
            Some(DataType::Value(VariantType::Int64)) => Variant::Int64(0),
            _ => Variant::Bool(false),
        };
        if let Some(v) = value::decode(&tagged, Some(&like), &|_| None) {
            self.property(&key, &v, part && key == "Size");
        }
        Ok(())
    }
}

// ---- which instances, which properties ----

fn is_a(class: &str, kind: &str) -> bool {
    class == kind || db().classes.get(class).is_some_and(|c| db().superclasses_iter(c).any(|k| k.name == kind))
}

fn is_part(class: &str) -> bool {
    is_a(class, "BasePart") && class != "Terrain"
}

/// Whether what an instance is, is reason enough for a line: [`QUIET`] and [`LOUD`] have the rule.
fn does_something(class: &str) -> bool {
    let kinds = db().classes.get(class).into_iter().flat_map(|c| db().superclasses_iter(c));
    for k in kinds {
        if LOUD.contains(&k.name) {
            return true;
        }
        if QUIET.contains(&k.name) {
            return false;
        }
    }
    true
}

/// The property `name` of `class`, an old name followed to its new one, and the class that declares it.
fn declared(class: &str, name: &str) -> Option<(&'static str, &'static PropertyDescriptor<'static>)> {
    let c = db().classes.get(class)?;
    let find = |name: &str| db().superclasses_iter(c).find_map(|k: &ClassDescriptor| Some((k.name, k.properties.get(name)?)));
    let (owner, p) = find(name)?;
    match &p.kind {
        PropertyKind::Alias { alias_for } => find(alias_for),
        _ => Some((owner, p)),
    }
}

/// Whether a property says what a thing does or where it is: [`ONLY`] and [`NEVER`] have the rule.
fn matters(owner: &str, p: &PropertyDescriptor) -> bool {
    match ONLY.iter().find(|(class, _)| *class == owner) {
        Some((_, names)) => names.contains(&p.name),
        None => does_something(owner) && !NEVER.contains(&p.name),
    }
}

/// Which of a unit's instances get a line for what they are and where they stand (not for a tag, an
/// attribute or what they hold).
fn reasons(tree: &Tree) -> Vec<bool> {
    let nodes = &tree.nodes;
    // the attachments that something in the unit is tied to; an ObjectValue only names one
    let mut tied: HashSet<usize> = HashSet::new();
    for n in nodes.iter().filter(|n| n.class != "ObjectValue") {
        tied.extend(n.props.values().filter_map(|v| if let Variant::Ref(r) = v { tree.node_of_ref(r) } else { None }));
    }
    // the names that a part of each Folder has a line for
    let mut named: HashSet<(usize, &str)> = HashSet::new();
    // inside a model that a Humanoid moves, attachments and constraints are its bones
    let mut body = vec![false; nodes.len()];
    let mut out = vec![false; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        body[i] = n.parent.is_some_and(|p| body[p]) || n.children.iter().any(|c| nodes[*c].class == "Humanoid");
        out[i] = if is_a(&n.class, "Attachment") {
            does_something(&n.class) && !tied.contains(&i) && !body[i]
        } else if is_a(&n.class, "Constraint") {
            does_something(&n.class) && !body[i]
        } else if does_something(&n.class) {
            !(body[i] && SCALES.contains(&n.name.as_str()))
        } else {
            // people keep named spots as parts in a Folder. One that nobody can see or bump into is
            // there for nothing else. One that nothing can bump into or touch is a look. Of the others
            // the first of each name has a line and the rest of that name are shapes: a name keeps its
            // line however many more there come to be
            let folder = n.parent.filter(|p| nodes[*p].class == "Folder" && is_part(&n.class));
            let off = |k: &str| matches!(n.props.get(k), Some(Variant::Bool(false)));
            let unseen = matches!(n.props.get("Transparency"), Some(Variant::Float32(t)) if *t >= 1.0);
            let look = off("CanCollide") && off("CanTouch");
            folder.is_some_and(|p| (unseen && off("CanCollide")) || (!look && named.insert((p, &n.name))))
        };
    }
    out
}

// ---- where things stand ----

/// Where each of a unit's instances is in the world, for those that have a place: a part, an
/// attachment on one, and a model by its pivot.
fn places(tree: &Tree) -> Vec<Option<CFrame>> {
    let mut out: Vec<Option<CFrame>> = vec![None; tree.nodes.len()];
    let mut models = vec![];
    for (i, n) in tree.nodes.iter().enumerate() {
        let own = match n.props.get("CFrame") {
            Some(Variant::CFrame(c)) => Some(c),
            _ => None,
        };
        if is_a(&n.class, "BasePart") {
            out[i] = own.copied();
        } else if is_a(&n.class, "Attachment") {
            // parents come first; an attachment's CFrame is seen from its parent
            let on = n.parent.and_then(|p| out[p]);
            out[i] = on.zip(own).map(|(on, own)| mul(&on, own));
        } else if is_a(&n.class, "Model") {
            models.push(i);
        }
    }
    for i in models {
        out[i] = pivot(tree, i, &out);
    }
    out
}

/// A model's pivot as Roblox has it: its PrimaryPart's, else the one that was set and saved, else
/// the middle of its parts' box.
fn pivot(tree: &Tree, i: usize, places: &[Option<CFrame>]) -> Option<CFrame> {
    let n = &tree.nodes[i];
    if let Some(Variant::Ref(r)) = n.props.get("PrimaryPart") {
        if let Some((p, at)) = tree.node_of_ref(r).and_then(|p| Some((p, places[p]?))) {
            return Some(match tree.nodes[p].props.get("PivotOffset") {
                Some(Variant::CFrame(off)) => mul(&at, off),
                _ => at,
            });
        }
    }
    let stale = matches!(n.props.get("NeedsPivotMigration"), Some(Variant::Bool(true)));
    if let (false, Some(Variant::OptionalCFrame(Some(c)))) = (stale, n.props.get("WorldPivotData")) {
        return Some(*c);
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let mut stack = n.children.clone();
    while let Some(x) = stack.pop() {
        let node = &tree.nodes[x];
        stack.extend(&node.children);
        let (Some(at), Some(Variant::Vector3(size)), true) = (places[x], node.props.get("Size"), is_a(&node.class, "BasePart")) else { continue };
        let reach = |row: &Vector3| (row.x.abs() * size.x + row.y.abs() * size.y + row.z.abs() * size.z) / 2.0;
        let (p, m) = (at.position, at.orientation);
        for (k, (mid, half)) in [(p.x, reach(&m.x)), (p.y, reach(&m.y)), (p.z, reach(&m.z))].into_iter().enumerate() {
            lo[k] = lo[k].min(mid - half);
            hi[k] = hi[k].max(mid + half);
        }
    }
    (lo[0] <= hi[0]).then(|| {
        let mid = |k: usize| (lo[k] + hi[k]) / 2.0;
        CFrame::new(Vector3::new(mid(0), mid(1), mid(2)), Matrix3::identity())
    })
}

/// `x` with at most `places` decimals, and never `-0`.
fn rounded(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k + 0.0
}

fn three(v: &Vector3, places: i32) -> [f64; 3] {
    [v.x, v.y, v.z].map(|x| rounded(x as f64, places))
}

fn spot(c: &CFrame) -> [f64; 3] {
    three(&c.position, 3)
}

/// `Orientation` as Studio shows it: degrees around x, y and z, applied in the order y, x, z.
/// (`Matrix3` holds rows.)
fn degrees(m: &Matrix3) -> [f64; 3] {
    let f = |x: f32| x as f64;
    let up = f(m.y.z);
    let (x, y, z) = if up.abs() > 0.999_999 {
        // straight up or down: only the sum of the other two is known, and Studio gives it to y
        (-up.signum() * std::f64::consts::FRAC_PI_2, (-up.signum() * f(m.x.y)).atan2(f(m.x.x)), 0.0)
    } else {
        ((-up).asin(), f(m.x.z).atan2(f(m.z.z)), f(m.y.x).atan2(f(m.y.y)))
    };
    // half a turn is the same both ways round; which one comes out hangs on the sign of a zero
    [x, y, z].map(|r| rounded(r.to_degrees(), 2)).map(|d| if d == -180.0 { 180.0 } else { d })
}

// ---- values ----

/// A name that is only letters, digits, `_` and `-` as it is, any other as a text.
fn plain(s: &str) -> String {
    let simple = !s.is_empty() && !s.starts_with("--") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if simple {
        s.into()
    } else {
        quoted(s)
    }
}

/// A text on one line: `\q` is a quote, `\l` a new line, `\\` a backslash.
fn quoted(s: &str) -> String {
    let one = s.replace("\r\n", "\n").replace('\r', "\n");
    format!("\"{}\"", one.replace('\\', "\\\\").replace('"', "\\q").replace('\n', "\\l"))
}

fn item_name(e: &str, value: u32) -> String {
    let name = db().enums.get(e).and_then(|d| d.items.iter().find(|(_, v)| **v == value)).map(|(n, _)| quoted(n));
    // an item that is newer than gate: its number
    name.unwrap_or_else(|| value.to_string())
}

/// A value as this form writes it, None for a kind that it has no way to write.
fn say(v: &Variant, enum_name: Option<&str>) -> Option<String> {
    let double = |x: f64| x.is_finite().then(|| (x + 0.0).to_string());
    let single = |x: f32| x.is_finite().then(|| (x + 0.0).to_string());
    let three = |x: f32, y: f32, z: f32| Some(format!("{},{},{}", single(x)?, single(y)?, single(z)?));
    match v {
        Variant::Bool(b) => Some(b.to_string()),
        Variant::Int32(n) => Some(n.to_string()),
        Variant::Int64(n) => Some(n.to_string()),
        Variant::Float32(x) => single(*x),
        Variant::Float64(x) => double(*x),
        Variant::String(s) => Some(quoted(s)),
        Variant::BinaryString(b) => std::str::from_utf8(b.as_ref()).ok().map(quoted),
        Variant::Enum(e) => Some(item_name(enum_name?, e.to_u32())),
        Variant::EnumItem(e) => Some(item_name(&e.ty, e.value)),
        // a team's colour is what ties a spawn to it, and scripts call it by its name
        Variant::BrickColor(b) => Some(quoted(&b.to_string())),
        Variant::Vector3(p) => three(p.x, p.y, p.z),
        Variant::Color3(c) => three(c.r, c.g, c.b),
        Variant::Color3uint8(c) => three(c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0),
        _ => None,
    }
}

/// How many characters a text has, when that is too many for a line.
fn too_long(v: &Variant) -> Option<usize> {
    let n = match v {
        Variant::String(s) => s.chars().count(),
        Variant::BinaryString(b) => String::from_utf8_lossy(b.as_ref()).chars().count(),
        _ => 0,
    };
    (n > LONG_TEXT).then_some(n)
}

/// A part's size: a measure in the world, so with as many decimals as a position.
fn say_size(v: &Variant) -> Option<String> {
    let Variant::Vector3(p) = v else { return None };
    let [x, y, z] = three(p, 3);
    Some(format!("{x},{y},{z}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_dom_weak::types::{Attributes, BrickColor, Color3, Color3uint8, Enum, Tags};
    use rbx_dom_weak::{InstanceBuilder, WeakDom};

    fn new(class: &str, name: &str) -> InstanceBuilder {
        InstanceBuilder::new(class).with_name(name)
    }

    fn v3(x: f32, y: f32, z: f32) -> Vector3 {
        Vector3::new(x, y, z)
    }

    fn at(x: f32, y: f32, z: f32) -> CFrame {
        CFrame::new(v3(x, y, z), Matrix3::identity())
    }

    fn part(name: &str, place: CFrame) -> InstanceBuilder {
        new("Part", name).with_property("CFrame", place).with_property("Size", v3(1.0, 2.0, 3.0))
    }

    /// Nothing can bump into it or touch it.
    fn no_touch(p: InstanceBuilder) -> InstanceBuilder {
        p.with_property("CanCollide", false).with_property("CanTouch", false)
    }

    fn tags(list: &[&str]) -> Tags {
        let mut t = Tags::new();
        list.iter().for_each(|x| t.push(x));
        t
    }

    fn rbxm(root: InstanceBuilder) -> Vec<u8> {
        let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
        let top = dom.root_ref();
        let r = dom.insert(top, root);
        let mut b = vec![];
        rbx_binary::to_writer(&mut b, &dom, &[r]).unwrap();
        b
    }

    /// A unit as its file gives it: written as an rbxm and read back.
    fn unit(root: InstanceBuilder) -> Tree {
        Tree::read(&rbxm(root)).unwrap()
    }

    /// A project on disk, fresh for each test: its tree, one unit (`u`) and other files as (path, text).
    /// Gives its project file.
    fn on_disk(name: &str, tree: &str, path: &str, root: InstanceBuilder, files: &[(&str, &str)]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("gate-outline-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let write = |rel: &str, b: &[u8]| {
            let f = d.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b).unwrap();
        };
        write("default.project.json", format!(r#"{{"gate": {{"world": "world"}}, "tree": {tree}}}"#).as_bytes());
        write("world/units.json", format!(r#"[{{"id": "u", "path": "{path}", "class": "Model"}}]"#).as_bytes());
        write("world/units/u.rbxm", &rbxm(root));
        files.iter().for_each(|(rel, text)| write(rel, text.as_bytes()));
        d.join("default.project.json")
    }

    fn outline(project: &str, units: Vec<(&str, InstanceBuilder)>, all: bool) -> Outline {
        let project: ProjectNode = serde_json::from_str(project).unwrap();
        let mut place = Place::default();
        place.project(&project).unwrap();
        for (path, root) in units {
            let decl = UnitDecl { id: "u".into(), path: path.into(), class: "Model".into(), owned: false, note: None };
            place.unit(&decl, &unit(root), &project).unwrap();
        }
        place.write(String::new(), vec![], all)
    }

    /// The text of one unit at `Workspace.<its name>`, without the line of Workspace and one step less deep.
    fn text_of(root: InstanceBuilder, all: bool) -> String {
        let text = outline("{}", vec![("Workspace.Dock", root)], all).text;
        text.lines().skip(1).map(|l| format!("{}\n", &l[2..])).collect()
    }

    #[test]
    fn outline_has_one_line_an_instance_in_the_form_that_tests_read() {
        let project = r#"{"$className": "DataModel",
            "StarterPlayer": {"$attributes": {"Credits": 500}},
            "Workspace": {"$className": "Workspace", "$properties": {"AuthorityMode": "Server", "Gravity": 196.2},
                "Map": {"$className": "Model"}},
            "ReplicatedStorage": {"Shared": {"$path": "src"}}}"#;
        let sign = new("SurfaceGui", "Face").with_child(new("TextLabel", "Sign").with_property("Text", "Opens at the prompt."));
        let prompt = new("ProximityPrompt", "Prompt").with_property("ActionText", "Get in").with_property("Attributes", Attributes::new().with("Asks", "Board"));
        let turned = CFrame::new(v3(0.0, 3.0, -20.0), Matrix3::new(v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0), v3(-1.0, 0.0, 0.0)));
        let boat = new("Model", "Boat")
            .with_property("WorldPivotData", Some(turned))
            .with_property("Attributes", Attributes::new().with("GateId", "abc").with("IntentionalFloat", true).with("Model", "Scout").with("Full", true))
            .with_property("Tags", tags(&["Boat"]))
            .with_child(new("Seat", "Seat").with_property("CFrame", at(0.0, 9.0, -20.0)).with_property("Size", v3(2.0, 1.0, 2.0)))
            .with_child(prompt);
        let dock = new("Model", "Dock")
            .with_property("WorldPivotData", Some(at(-20.0, 3.0, -10.0)))
            .with_property("Tags", tags(&["GateUnit", "Exhibit"]))
            .with_property("Attributes", Attributes::new().with("GateUnit", "dock").with("Reach", 90.0).with("Wait", 0.5))
            .with_child(part("Board", at(-20.0, 8.0, 2.0)).with_child(sign))
            .with_child(boat)
            .with_child(part("Post", at(0.0, 0.0, 0.0)).with_child(new("Decal", "Moss")));
        let o = outline(project, vec![("Workspace.Map.Harbour.Dock", dock)], false);
        let want = r#"StarterPlayer Credits=500
Workspace :AuthorityMode="Server"
  Map Model
    Harbour Folder
      Dock Model #Exhibit @-20,3,-10 Reach=90 Wait=0.5
        Board Part @-20,8,2 :Size=1,2,3
          Face SurfaceGui
            Sign TextLabel :Text="Opens at the prompt."
        Boat Model #Boat @0,3,-20 :Orientation=0,90,0 Full=true Model="Scout"
          Seat Seat @0,9,-20 :Size=2,1,2
          Prompt ProximityPrompt :ActionText="Get in" Asks="Board"
        -- 2 more
"#;
        assert_eq!(o.text, want);
        assert_eq!((o.lines, o.left_out), (11, 2));
    }

    #[test]
    fn outline_gives_lines_for_a_reason_and_counts_the_rest() {
        let used = new("Attachment", "Used");
        let hinge = new("HingeConstraint", "Hinge").with_property("Attachment0", used.referent());
        let body = new("Model", "Keeper")
            .with_child(new("Humanoid", "Humanoid").with_child(new("NumberValue", "HeadScale")))
            .with_child(new("IntValue", "Wage"))
            .with_child(
                part("Arm", at(0.0, 0.0, 0.0))
                    .with_child(new("Attachment", "Grip").with_child(new("Vector3Value", "OriginalPosition")))
                    .with_child(new("BallSocketConstraint", "Elbow")),
            );
        let dock = || {
            new("Folder", "Dock")
                // spots: a name of its own in a Folder, and whatever nobody can see or bump into
                .with_child(part("Spot", at(1.0, 0.0, 0.0)))
                .with_child(no_touch(part("Unseen", at(2.0, 0.0, 0.0))).with_property("Transparency", 1.0f32))
                .with_child(no_touch(part("Unseen", at(2.5, 0.0, 0.0))).with_property("Transparency", 1.0f32))
                // of many with one name the first, seen or not; one that nothing can bump into or touch is a look
                .with_child(part("Plank", at(3.0, 0.0, 0.0)))
                .with_child(part("Plank", at(4.0, 0.0, 0.0)))
                .with_child(part("Wall", at(3.0, 0.0, 0.0)).with_property("Transparency", 1.0f32))
                .with_child(part("Wall", at(4.0, 0.0, 0.0)).with_property("Transparency", 1.0f32))
                .with_child(no_touch(part("Moss", at(5.0, 0.0, 0.0))))
                // looks and holders have no line, whatever holds something does
                .with_child(new("Model", "Crate").with_child(part("Lid", at(0.0, 0.0, 0.0)).with_child(new("SpecialMesh", "Mesh"))))
                .with_child(new("Model", "Lamp").with_child(part("Bulb", at(0.0, 0.0, 0.0)).with_child(new("PointLight", "Glow"))))
        };
        let want = "Dock Folder
  Spot Part @1,0,0 :Size=1,2,3
  Unseen Part @2,0,0 :CanCollide=false :Size=1,2,3
  Unseen Part @2.5,0,0 :CanCollide=false :Size=1,2,3
  Plank Part @3,0,0 :Size=1,2,3
  Wall Part @3,0,0 :Size=1,2,3
  Lamp Model @0,0,0
    Bulb Part @0,0,0 :Size=1,2,3
      Glow PointLight
  -- 6 more
";
        assert_eq!(text_of(dock(), false), want);
        // every instance, and nothing left to count
        let all = text_of(dock(), true);
        assert_eq!(all.lines().count(), 15, "{all}");
        assert!(all.contains("    Lid Part @0,0,0 :Size=1,2,3\n      Mesh SpecialMesh\n") && !all.contains("more"), "{all}");

        // an attachment that something is tied to is no spot, and those of a body are its bones, as
        // the values are that it is scaled by; a class that nobody thought of has a line
        let rest = new("Model", "Dock")
            .with_child(part("Door", at(1.0, 2.0, 3.0)).with_child(used).with_child(new("Attachment", "Handle").with_property("CFrame", at(0.5, 0.0, 0.0))).with_child(hinge))
            .with_child(body)
            .with_child(new("TideGauge", "Tide"));
        let want = "Dock Model @0.5,1,1.5
  Door Part @1,2,3 :Size=1,2,3
    Handle Attachment @1.5,2,3
    Hinge HingeConstraint
    -- 1 more
  Keeper Model @0,0,0
    Humanoid Humanoid
      -- 1 more
    Wage IntValue
    -- 4 more
  Tide TideGauge
";
        assert_eq!(text_of(rest, false), want);
    }

    /// Whoever reads `Dock.Goal` still finds it when a second one is there, and `git diff` takes no line
    /// away where something was added.
    #[test]
    fn outline_takes_no_line_away_for_what_is_added() {
        let goal = |x: f32| part("Goal", at(x, 0.0, 0.0));
        let one = "Dock Folder\n  Goal Part @1,0,0 :Size=1,2,3\n";
        assert_eq!(text_of(new("Folder", "Dock").with_child(goal(1.0)), false), one);
        assert_eq!(text_of(new("Folder", "Dock").with_children([goal(1.0), goal(2.0), goal(3.0)]), false), format!("{one}  -- 2 more\n"));
        // not even a look of that name before it
        assert_eq!(text_of(new("Folder", "Dock").with_children([no_touch(goal(2.0)), goal(1.0)]), false), format!("{one}  -- 1 more\n"));
    }

    #[test]
    fn outline_quotes_names_and_texts() {
        let long = "x".repeat(LONG_TEXT + 1);
        let dock = new("Folder", "Dock")
            .with_property("Tags", tags(&["Kill Brick", "a-b_2"]))
            .with_property("Attributes", Attributes::new().with("Say", "a \"b\"\\\r\nc\nd").with("Away", at(1.0, 2.0, 3.0)).with("Notes", long.clone()))
            .with_child(new("StringValue", "Left Arm").with_property("Value", long))
            .with_child(new("StringValue", "--").with_property("Value", "#1 = 2"))
            .with_child(new("StringValue", ""))
            .with_child(new("StringValue", "Größe"))
            .with_child(new("StringValue", "say \"hi\""));
        let want = r##"Dock Folder #"Kill Brick" #a-b_2 Say="a \qb\q\\\lc\ld"
  -- not in this text: Away (CFrame), Notes (1001 characters)
  "Left Arm" StringValue
    -- not in this text: :Value (1001 characters)
  "--" StringValue :Value="#1 = 2"
  "" StringValue
  "Größe" StringValue
  "say \qhi\q" StringValue
"##;
        assert_eq!(text_of(dock, false), want);
    }

    #[test]
    fn outline_says_only_what_matters_and_is_no_default() {
        let dock = new("Folder", "Dock")
            .with_property("Attributes", Attributes::new().with("GateOpen", false).with("GateFolder", true).with("GateProps", "{}").with("RBX_Seen", 1.0).with("Glow", Color3::new(1.0, 0.5, 0.0)))
            // of a part its size, always, and whether it stops what moves; not how it looks
            .with_child(
                new("Part", "Wall")
                    .with_property("Size", v3(4.0, 1.2, 2.0))
                    .with_property("CFrame", at(0.0, 0.0, 0.0))
                    .with_property("Anchored", true)
                    .with_property("Transparency", 0.5f32)
                    .with_property("Color", Color3uint8::new(1, 2, 3)),
            )
            .with_child(
                new("ProximityPrompt", "Prompt")
                    .with_property("ActionText", "Interact")
                    .with_property("HoldDuration", 0.35f32)
                    .with_property("KeyboardKeyCode", Enum::from_u32(113))
                    .with_property("RequiresLineOfSight", false),
            )
            .with_child(new("SpotLight", "Beam").with_property("Range", 24.0f32).with_property("Brightness", 9.0f32).with_property("Color", Color3::new(1.0, 0.0, 0.0)).with_property("Enabled", false))
            .with_child(new("SpawnLocation", "Start").with_property("CFrame", at(0.0, 0.0, 0.0)).with_property("Size", v3(1.0, 1.0, 1.0)).with_property("TeamColor", BrickColor::from_number(21).unwrap()))
            .with_child(new("AlignPosition", "Pull").with_property("MaxForce", f32::INFINITY).with_property("Responsiveness", 200.0f32))
            .with_child(new("Script", "Tick").with_property("Source", "print(1)"))
            .with_child(new("TextButton", "Go").with_property("Text", "Button").with_property("TextSize", 30.0f32).with_property("Visible", false));
        let want = r#"Dock Folder GateOpen=false Glow=1,0.5,0
  Wall Part @0,0,0 :Size=4,1.2,2
  Prompt ProximityPrompt :HoldDuration=0.35 :KeyboardKeyCode="Q" :RequiresLineOfSight=false
  Beam SpotLight :Enabled=false :Range=24
  Start SpawnLocation @0,0,0 :Size=1,1,1 :TeamColor="Bright red"
  Pull AlignPosition :Responsiveness=200
    -- not in this text: :MaxForce (inf)
  Tick Script
  Go TextButton :Visible=false
"#;
        assert_eq!(text_of(dock, false), want);
    }

    #[test]
    fn outline_places_a_model_by_its_pivot() {
        // a quarter turn around y, a lean of 90 degrees up, and a small one that needs rounding
        let quarter = Matrix3::new(v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0), v3(-1.0, 0.0, 0.0));
        let up = Matrix3::new(v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0));
        let half = Matrix3::new(v3(-1.0, 0.0, -0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, -1.0));
        assert_eq!(degrees(&quarter), [0.0, 90.0, 0.0]);
        assert_eq!(degrees(&up), [90.0, 0.0, 0.0]);
        assert_eq!(degrees(&half), [0.0, 180.0, 0.0]);
        let (sin, cos) = (30f32.to_radians().sin(), 30f32.to_radians().cos());
        assert_eq!(degrees(&Matrix3::new(v3(cos, -sin, 0.0), v3(sin, cos, 0.0), v3(0.0, 0.0, 1.0))), [0.0, 0.0, 30.0]);

        // the PrimaryPart's own pivot, seen from the part
        let first = part("First", CFrame::new(v3(10.0, 0.0, 0.0), quarter)).with_property("PivotOffset", at(0.0, -1.0, 2.0));
        let led = new("Model", "Led").with_property("PrimaryPart", first.referent()).with_property("WorldPivotData", Some(at(7.0, 7.0, 7.0))).with_child(first);
        let saved = new("Model", "Saved").with_property("WorldPivotData", Some(at(1.23456, -0.0001, 0.0))).with_child(part("P", at(50.0, 0.0, 0.0)));
        // no pivot was ever set: the middle of the box around its parts, turned ones too
        let boxed = new("Model", "Boxed").with_child(part("A", at(0.0, 0.0, 0.0))).with_child(new("Folder", "In").with_child(part("B", CFrame::new(v3(10.0, 4.0, 0.0), quarter))));
        let empty = new("Model", "Empty");
        let dock = new("Folder", "Dock").with_children([led, saved, boxed, empty]);
        let text = text_of(dock, true);
        for want in ["  Led Model @12,-1,0 :Orientation=0,90,0\n", "  Saved Model @1.235,0,0\n", "  Boxed Model @5.5,2,0\n", "      B Part @10,4,0 :Orientation=0,90,0 :Size=1,2,3\n", "  Empty Model\n"] {
            assert!(text.contains(want), "{want}\n{text}");
        }
    }

    #[test]
    fn outline_keeps_the_order_of_the_files() {
        let project = r#"{"Workspace": {"Zinc": {"$className": "StringValue"}, "Ash": {"$className": "StringValue"}}, "Lighting": {"$properties": {"ClockTime": 9}, "Sky": {"$className": "Sky"}}, "SoundService": {}}"#;
        let dock = || new("Folder", "Dock").with_child(new("BoolValue", "B")).with_child(new("BoolValue", "A"));
        let o = outline(project, vec![("Workspace.Zone.Dock", dock()), ("ServerStorage.Dock", dock())], false);
        let want = "Workspace\n  Zinc StringValue\n  Ash StringValue\n  Zone Folder\n    Dock Folder\n      B BoolValue\n      A BoolValue\nLighting\n  -- 1 more\nServerStorage\n  Dock Folder\n    B BoolValue\n    A BoolValue\n";
        assert_eq!(o.text, want);
        assert_eq!(outline(project, vec![("Workspace.Zone.Dock", dock()), ("ServerStorage.Dock", dock())], false).text, want);
    }

    #[test]
    fn outline_reads_the_nodes_of_the_project_file() {
        let project = r#"{"Workspace": {
            "Base": {"$className": "Part", "$properties": {"Size": [512, 1, 512], "Position": [0, -0.5, 0], "Material": "Mud", "CanCollide": false, "Tags": ["Floor"], "Attributes": {"Depth": 2}}},
            "Code": {"$path": "code", "Gear": {"$className": "Tool", "$properties": {"ToolTip": "Dig", "RequiresHandle": false}}, "Step": {"$className": "Part", "$properties": {"Position": [1, 2, 3]}}},
            "Built": {"$path": "out"}},
            "Lighting": {"$className": "Lighting", "$properties": {"Ambient": "no colour at all"}}}"#;
        let want = "Workspace\n  Base Part #Floor @0,-0.5,0 :CanCollide=false :Size=512,1,512 Depth=2\n  Code Instance\n    -- not in this text: its class (code isn't there)\n    Gear Tool :RequiresHandle=false :ToolTip=\"Dig\"\n    Step Part @1,2,3\n";
        assert_eq!(outline(project, vec![], false).text, want);
        // what is only there for a `$path` is code and not in the place's text; below the services a
        // name is no class
        let code = r#"{"StarterPlayer": {"StarterPlayerScripts": {"$className": "StarterPlayerScripts", "TS": {"$path": "out/client"}}},
            "ReplicatedStorage": {"$className": "ReplicatedStorage", "include": {"$path": "include", "node_modules": {"$className": "Folder", "lib": {"$path": "lib"}}}, "Chat": {"TS": {"$path": "out/shared"}}}}"#;
        assert_eq!((outline(code, vec![], false).text, outline(code, vec![], true).text), Default::default());
        assert_eq!(outline(code, vec![("ReplicatedStorage.Chat.Bell", new("Sound", "Bell"))], false).text, "ReplicatedStorage\n  Chat Folder\n    Bell Sound\n");
        // a value that matters and can't be read stops it, with the place where to look
        let wrong: ProjectNode = serde_json::from_str(r#"{"Workspace": {"$properties": {"Gravity": "low"}}}"#).unwrap();
        let e = Place::default().project(&wrong).unwrap_err();
        assert!(e.contains("Workspace: Workspace.Gravity") && e.contains("wants a number"), "{e}");
    }

    #[test]
    fn outline_takes_the_class_behind_a_path_from_its_file() {
        let tree = r#"{
            "ReplicatedStorage": {
                "Main": {"$path": "src/Main.server.luau", "$properties": {"RunContext": "Client", "Archivable": false}},
                "Shared": {"$path": "src/shared", "$attributes": {"Version": 2}},
                "Plain": {"$path": "src/plain", "$properties": {"RunContext": "Client"}},
                "Late": {"$path": "out/Late.server.luau", "$properties": {"RunContext": "Client", "Archivable": false}, "$attributes": {"Open": true}}},
            "StarterGui": {
                "Hud": {"$path": "src/Hud.model.json", "$properties": {"Enabled": false}},
                "Shop": {"$className": "ScreenGui", "$path": "out/shop", "$properties": {"Enabled": false}}}}"#;
        let files = [("src/Main.server.luau", ""), ("src/shared/init.luau", ""), ("src/plain/A.luau", ""), ("src/Hud.model.json", r#"{"className": "ScreenGui"}"#)];
        let project = on_disk("mapped", tree, "ReplicatedStorage.Shared.Bell", new("Sound", "Bell"), &files);
        // a property is read by the class that the file has, and a unit's parent has that one too. What
        // isn't built yet has none, and a property that can't be read is named: no reason to stop
        let want = "-- what stands in the place, written by gate world tree --all
ReplicatedStorage
  Main Script :RunContext=\"Client\"
  Shared ModuleScript Version=2
    Bell Sound
  Plain Folder
    -- not in this text: :RunContext (Folder has no property RunContext)
  Late Instance Open=true
    -- not in this text: its class (out/Late.server.luau isn't there), :RunContext
StarterGui
  Hud ScreenGui :Enabled=false
  Shop ScreenGui :Enabled=false
";
        assert_eq!(read(&project, &[], true).map(|o| o.text).as_deref(), Ok(want));
        let one = "-- what stands in the place, written by gate world tree u\nReplicatedStorage\n  Shared ModuleScript\n    Bell Sound\n";
        assert_eq!(read(&project, &["u".into()], false).map(|o| o.text).as_deref(), Ok(one));
        let _ = std::fs::remove_dir_all(project.parent().unwrap());
    }

    /// A slip in the folder's name or a file that is gone must not read as a place with nothing in it.
    #[test]
    fn outline_wants_the_world_that_the_project_names() {
        let project = on_disk("world", r#"{"Workspace": {"$properties": {"Gravity": 60}}}"#, "Workspace.Buoy", part("Buoy", at(1.0, 0.0, 0.0)), &[]);
        let world = project.with_file_name("world");
        let text = || read(&project, &[], false).map(|o| o.text);
        assert!(text().unwrap().contains("Buoy Part"));
        std::fs::remove_file(world.join("units.json")).unwrap();
        let e = text().unwrap_err();
        assert!(e.contains("units.json is missing") && e.contains("from main"), "{e}");
        // a new game's world has nothing in it yet
        let empty = "-- what stands in the place, written by gate world tree\n-- no units yet\nWorkspace :Gravity=60\n";
        std::fs::remove_dir_all(world.join("units")).unwrap();
        assert_eq!(text().as_deref(), Ok(empty));
        // git keeps no empty folder, so the error says what a game without units does
        std::fs::remove_dir_all(&world).unwrap();
        let e = text().unwrap_err();
        assert!(e.contains("gate.world") && e.contains("isn't there") && e.contains("gate world add") && e.contains("a units.json with []"), "{e}");
        std::fs::create_dir(&world).unwrap();
        std::fs::write(world.join("units.json"), "[]").unwrap();
        assert_eq!(text().as_deref(), Ok(empty));
        let _ = std::fs::remove_dir_all(project.parent().unwrap());
    }

    #[test]
    fn outline_leaves_out_what_studio_grows() {
        let grown = new("GeneratedFolder", "Generated").with_child(new("Seat", "Seat")).with_child(part("P", at(0.0, 0.0, 0.0)));
        let dock = new("ProceduralModel", "Dock").with_property("Size", v3(8.0, 6.0, 8.0)).with_property("Attributes", Attributes::new().with("Rows", 3.0)).with_child(grown);
        let want = "Dock ProceduralModel @0,0,0 :Size=8,6,8 Rows=3\n";
        assert_eq!(text_of(dock, true), want);
    }

    /// A slip of the pen in the tables would change what gets a line without a word.
    #[test]
    fn outline_tables_name_real_classes_and_properties() {
        for class in QUIET.iter().chain(LOUD).chain(ONLY.iter().map(|(c, _)| c)) {
            assert!(db().classes.contains_key(class), "{class}");
        }
        for (class, names) in ONLY {
            for p in *names {
                assert!(db().classes[class].properties.contains_key(p), "{class}.{p}");
            }
        }
        for p in NEVER {
            assert!(db().classes.values().any(|c| c.properties.contains_key(p)), "{p}");
        }
        for class in LOUD {
            let above = db().superclasses_iter(&db().classes[class]).skip(1).any(|k| QUIET.contains(&k.name));
            assert!(above, "{class} needs no exception");
        }
    }
}
