use crate::*;
use argus_domain::{Component, normalize, package_name, stable};
use packageurl::PackageUrl;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::str::FromStr;

pub fn inventory_format(format: &str) -> bool {
    matches!(
        format,
        "device_json" | "device_csv" | "cyclonedx" | "spdx" | "npm_lock" | "cargo_lock" | "uv_lock"
    )
}
fn value(v: &Value) -> &str {
    v.as_str().unwrap_or("").trim()
}
fn optional(v: &Value) -> Option<String> {
    Some(value(v))
        .filter(|s| !s.is_empty() && !matches!(*s, "NOASSERTION" | "NONE" | "unknown"))
        .map(str::to_string)
}
fn string_list(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(optional)
        .collect()
}
fn package(
    base: &Component,
    name: &str,
    version: Option<String>,
    ecosystem: &str,
    reference: &str,
) -> Component {
    let mut c = base.clone();
    c.product = name.into();
    c.version = version;
    c.ecosystem = ecosystem.into();
    c.original_ref = reference.into();
    c
}
fn set_purl(c: &mut Component, raw: &str) -> Result<()> {
    let p = PackageUrl::from_str(raw).map_err(|_| err("invalid_purl"))?;
    let eco = ecosystem(p.ty());
    if !c.ecosystem.is_empty() && c.ecosystem != eco {
        return Err(err("conflicting_ecosystem"));
    }
    c.ecosystem = eco;
    let debian = c.ecosystem == "deb" && p.namespace() == Some("debian");
    c.product = match p.namespace() {
        _ if debian => p.name().to_string(),
        Some(ns) => format!("{ns}/{}", p.name()),
        None => p.name().to_string(),
    };
    if let Some(version) = p.version() {
        if c.version.as_ref().is_some_and(|v| v != version) {
            return Err(err("conflicting_version"));
        }
        c.version = Some(version.into());
    }
    for (key, field) in [("arch", &mut c.arch), ("distro", &mut c.distro)] {
        if let Some(s) = p.qualifiers().get(key) {
            let v = if key == "distro" {
                distribution(s)
            } else {
                normalize(s)
            };
            if !field.is_empty() && *field != v {
                return Err(err("conflicting_platform"));
            }
            *field = v;
        }
    }
    if debian && !c.distro.is_empty() && c.distro != "unknown" && !c.distro.starts_with("debian-") {
        return Err(err("conflicting_platform"));
    }
    c.purl = Some(p.to_string());
    Ok(())
}
struct Collector {
    base: Component,
    parsed: Parsed,
    seen: HashMap<String, Option<String>>,
}
impl Collector {
    fn issue(&mut self, row: usize, code: &str) {
        self.parsed.issues.push(Issue {
            row,
            code: code.into(),
        });
    }
    fn add(&mut self, row: usize, record: Result<Component>) -> Result<()> {
        let c = match record {
            Ok(v) => v,
            Err(e) => {
                self.issue(row, &e.code);
                return Ok(());
            }
        };
        if self.parsed.batch.components.len() + self.parsed.issues.len() >= MAX_ROWS {
            return Err(err("too_many_items"));
        }
        if !valid_id(&c.product)
            || !valid_id(&c.asset)
            || c.version.as_deref().is_some_and(|v| !valid_id(v))
            || c.platform.len() > 128
            || c.dependencies.len() > 10_000
            || c.path.len() > 128
            || c.original_ref.len() > 2048
        {
            self.issue(row, "invalid_component");
            return Ok(());
        }
        let k = c.key();
        if let Some(prev) = self.seen.get(&k) {
            if prev == &c.version {
                self.issue(row, "duplicate_component");
                return Ok(());
            }
            return Err(error_detail("ambiguous_component", json!({"row":row})));
        }
        self.seen.insert(k, c.version.clone());
        self.parsed.batch.components.push(c);
        Ok(())
    }
    fn device(&self, v: &Value, opts: &ImportOptions) -> Result<Component> {
        let field = |key: &str| &v[opts.mapping.get(key).map_or(key, String::as_str)];
        let mut c = self.base.clone();
        c.asset = value(field("asset")).into();
        c.product = value(field("product")).into();
        c.platform = normalize(value(field("platform")));
        c.ecosystem = ecosystem(value(field("ecosystem")));
        c.version = optional(field("version"));
        c.coverage = normalize(value(field("coverage")));
        c.scope = optional(field("scope")).unwrap_or_else(|| {
            if opts.scope.is_empty() {
                "deployed".into()
            } else {
                opts.scope.clone()
            }
        });
        c.collected_at = Time::from_str(value(field("collected_at")))
            .map_err(|_| err("invalid_collection_time"))?;
        if c.collected_at > c.observed_at {
            return Err(err("future_evidence"));
        }
        if !matches!(c.coverage.as_str(), "complete" | "partial" | "unknown")
            || c.platform.is_empty()
            || !matches!(
                c.scope.as_str(),
                "source" | "build" | "deployed" | "unknown"
            )
        {
            return Err(err("missing_scope"));
        }
        if !field("version").is_null() && !field("version").is_string() {
            return Err(err("invalid_version"));
        }
        c.arch = normalize(value(field("arch")));
        c.distro = distribution(value(field("distro")));
        c.branch = normalize(value(field("branch")));
        c.critical = field("critical") == true || matches!(value(field("critical")), "1" | "true");
        c.conditions = if field("conditions").is_array() {
            string_list(field("conditions"))
        } else {
            value(field("conditions"))
                .split('|')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        };
        c.snapshot = stable(&[
            &self.base.snapshot,
            &c.collected_at.to_rfc3339(),
            &c.coverage,
        ]);
        if let Some(purl) = optional(field("purl")) {
            set_purl(&mut c, &purl)?;
        }
        c.original_ref = stable(&[&c.asset, &c.product, &c.platform, &c.scope]);
        Ok(c)
    }
    fn bom(&mut self, v: &Value, cyclone: bool) -> Result<()> {
        if cyclone
            && (v["bomFormat"] != "CycloneDX" || !matches!(value(&v["specVersion"]), "1.5" | "1.6"))
            || !cyclone && v["spdxVersion"] != "SPDX-2.3"
        {
            return Err(err("unsupported_bom"));
        }
        let mut deps = HashMap::<String, Vec<String>>::new();
        if cyclone {
            for d in v["dependencies"].as_array().into_iter().flatten() {
                deps.insert(value(&d["ref"]).into(), string_list(&d["dependsOn"]));
            }
        } else {
            for d in v["relationships"].as_array().into_iter().flatten() {
                let a = value(&d["spdxElementId"]);
                let b = value(&d["relatedSpdxElement"]);
                let (a, b) = match value(&d["relationshipType"]) {
                    "DEPENDS_ON" => (a, b),
                    "DEPENDENCY_OF" | "RUNTIME_DEPENDENCY_OF" | "DEV_DEPENDENCY_OF" => (b, a),
                    _ => continue,
                };
                deps.entry(a.into()).or_default().push(b.into());
            }
        }
        let collected = if cyclone {
            value(&v["metadata"]["timestamp"])
        } else {
            value(&v["creationInfo"]["created"])
        };
        if !collected.is_empty() {
            self.base.collected_at = collected
                .parse()
                .map_err(|_| err("invalid_collection_time"))?;
            if self.base.collected_at > self.base.observed_at {
                return Err(err("future_evidence"));
            }
        }
        let items = v[if cyclone { "components" } else { "packages" }]
            .as_array()
            .ok_or_else(|| err("missing_packages"))?;
        let mut todo = VecDeque::from_iter(items);
        let mut row = 0;
        while let Some(item) = todo.pop_front() {
            row += 1;
            if cyclone {
                todo.extend(item["components"].as_array().into_iter().flatten());
            }
            let reference = value(&item[if cyclone { "bom-ref" } else { "SPDXID" }]);
            let name = value(&item["name"]);
            let mut c = package(
                &self.base,
                name,
                optional(&item[if cyclone { "version" } else { "versionInfo" }]),
                "",
                reference,
            );
            c.dependencies = deps.get(reference).cloned().unwrap_or_default();
            c.license = if cyclone {
                let list = item["licenses"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| {
                        optional(&l["license"]["id"])
                            .or_else(|| optional(&l["license"]["name"]))
                            .or_else(|| optional(&l["expression"]))
                    })
                    .collect::<Vec<_>>();
                (!list.is_empty()).then(|| list.join(" AND "))
            } else {
                optional(&item["licenseConcluded"]).or_else(|| optional(&item["licenseDeclared"]))
            };
            let purl = if cyclone {
                optional(&item["purl"])
            } else {
                item["externalRefs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|r| value(&r["referenceType"]).eq_ignore_ascii_case("purl"))
                    .and_then(|p| optional(&p["referenceLocator"]))
            };
            let result = if let Some(purl) = purl {
                set_purl(&mut c, &purl).map(|_| c)
            } else {
                Ok(c)
            };
            self.add(row, result)?;
        }
        Ok(())
    }
}

struct LockNode {
    key: String,
    name: String,
    version: Option<String>,
    deps: Vec<String>,
    dev: Vec<String>,
    is_root: bool,
    development: bool,
    license: Option<String>,
}
fn keys(value: &Value) -> Vec<String> {
    value
        .as_object()
        .into_iter()
        .flat_map(|m| m.keys().cloned())
        .collect()
}
fn deps_names(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            if let Some(raw) = entry.as_str() {
                raw.split_whitespace().next().map(str::to_owned)
            } else {
                optional(&entry["name"])
            }
        })
        .collect()
}
fn lock_nodes(data: &Value, fmt: &str, project: &str) -> Result<Vec<LockNode>> {
    let mut nodes = vec![];
    if fmt == "npm_lock" {
        if !matches!(data["lockfileVersion"].as_u64(), Some(2 | 3)) {
            return Err(err("unsupported_lock"));
        }
        for (key, item) in data["packages"]
            .as_object()
            .ok_or_else(|| err("missing_packages"))?
        {
            if key.starts_with('/') || key.contains('\\') || key.split('/').any(|seg| seg == "..") {
                return Err(err("unsafe_path"));
            }
            let is_root = key.is_empty();
            let name = optional(&item["name"]).unwrap_or_else(|| {
                key.rsplit("node_modules/")
                    .next()
                    .unwrap_or(key)
                    .to_string()
            });
            let mut deps = keys(&item["dependencies"]);
            deps.extend(keys(&item["optionalDependencies"]));
            nodes.push(LockNode {
                key: key.clone(),
                name,
                version: optional(&item["version"]),
                deps,
                dev: keys(&item["devDependencies"]),
                is_root,
                development: item["dev"] == true,
                license: optional(&item["license"]),
            });
        }
    } else {
        let uv = fmt == "uv_lock";
        if !matches!(
            (uv, data["version"].as_u64()),
            (true, Some(1)) | (false, Some(1..=4))
        ) {
            return Err(err("unsupported_lock"));
        }
        for item in data["package"]
            .as_array()
            .ok_or_else(|| err("missing_packages"))?
        {
            let name = value(&item["name"]);
            let is_root = if uv {
                item["source"]["editable"] == "." || item["source"]["virtual"] == "."
            } else {
                item["source"].is_null() && name == project
            };
            let mut dev = vec![];
            for v in item["dev-dependencies"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
            {
                dev.extend(deps_names(v));
            }
            nodes.push(LockNode {
                key: format!("{name}@{}", value(&item["version"])),
                name: name.into(),
                version: optional(&item["version"]),
                deps: deps_names(&item["dependencies"]),
                dev,
                is_root,
                development: false,
                license: None,
            });
        }
    }
    if nodes.is_empty() || nodes.len() > MAX_ROWS {
        return Err(err("invalid_lock"));
    }
    if fmt == "cargo_lock" && !nodes.iter().any(|n| n.is_root) {
        let roots: Vec<_> = data["package"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(_, v)| v["source"].is_null())
            .map(|(i, _)| i)
            .collect();
        if roots.len() == 1 {
            nodes[roots[0]].is_root = true;
        }
    }
    Ok(nodes)
}

impl Collector {
    fn locks(&mut self, v: &Value, fmt: &str) -> Result<()> {
        let nodes = lock_nodes(v, fmt, &self.base.asset)?;
        let eco = match fmt {
            "uv_lock" => "pypi",
            "cargo_lock" => "cargo",
            _ => "npm",
        };
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_key = HashMap::new();
        let mut queue = VecDeque::new();
        let mut paths = HashMap::new();
        for (index, n) in nodes.iter().enumerate() {
            by_name
                .entry(package_name(eco, &n.name))
                .or_default()
                .push(index);
            by_key.insert(n.key.clone(), index);
            if n.is_root {
                paths.insert(index, (vec![self.base.asset.clone()], false));
                queue.push_back(index);
            }
        }
        let mut visits = 0;
        while let Some(i) = queue.pop_front() {
            let current = &nodes[i];
            let (path, dev) = paths[&i].clone();
            if path.len() >= 128 {
                continue;
            }
            for (name, development) in current
                .deps
                .iter()
                .map(|s| (s, false))
                .chain(current.dev.iter().map(|s| (s, true)))
            {
                visits += 1;
                if visits > 1_000_000 {
                    return Err(err("too_many_dependencies"));
                }
                let target = if eco == "npm" {
                    let mut parent = current.key.as_str();
                    loop {
                        let key = if parent.is_empty() {
                            format!("node_modules/{name}")
                        } else {
                            format!("{parent}/node_modules/{name}")
                        };
                        if let Some(index) = by_key.get(&key) {
                            break Some(*index);
                        }
                        if parent.is_empty() {
                            break None;
                        }
                        parent = parent.rsplit_once("/node_modules/").map_or("", |(s, _)| s);
                    }
                } else {
                    by_name
                        .get(&package_name(eco, name))
                        .and_then(|indices| (indices.len() == 1).then(|| indices[0]))
                };
                if let Some(j) = target
                    && !paths.contains_key(&j)
                {
                    let mut next = path.clone();
                    next.push(nodes[j].name.clone());
                    paths.insert(j, (next, dev || development));
                    queue.push_back(j);
                }
            }
        }
        for (i, n) in nodes.iter().enumerate().filter(|(_, n)| !n.is_root) {
            let mut c = package(&self.base, &n.name, n.version.clone(), eco, &n.key);
            c.license = n.license.clone();
            c.dependencies = n.deps.iter().chain(&n.dev).cloned().collect();
            if let Some((path, dev)) = paths.get(&i) {
                c.path = path.clone();
                c.dependency = if *dev || n.development {
                    "development"
                } else if path.len() == 2 {
                    "direct"
                } else {
                    "transitive"
                }
                .into();
            } else {
                c.dependency = if n.development {
                    "development"
                } else {
                    "unknown"
                }
                .into();
                if by_name
                    .get(&package_name(eco, &n.name))
                    .is_some_and(|v| v.len() > 1)
                {
                    c.path = vec![n.key.clone()]
                }
            }
            if let Some(version) = &c.version {
                let s = format!("pkg:{eco}/{}@{version}", n.name.replace('@', "%40"));
                if let Ok(p) = PackageUrl::from_str(&s) {
                    c.purl = Some(p.to_string())
                }
            }
            self.add(i + 1, Ok(c))?;
        }
        Ok(())
    }
}

pub fn parse_inventory(opts: &ImportOptions, bytes: &[u8], at: Time) -> Result<Parsed> {
    if bytes.len() > MAX_DOWNLOAD {
        return Err(err("file_too_large"));
    }
    let fmt = opts.format.as_str();
    if !inventory_format(fmt) {
        return Err(err("unsupported_format"));
    }
    if !fmt.starts_with("device_") && !valid_id(&opts.project) {
        return Err(err("missing_project"));
    }
    if !matches!(
        opts.scope.as_str(),
        "" | "deployed" | "source" | "build" | "unknown"
    ) || opts.mapping.len() > 30
        || opts.mapping.values().any(|v| !valid_id(v))
    {
        return Err(err("invalid_mapping"));
    }
    let map = opts.mapping.iter().collect::<BTreeMap<_, _>>();
    let snapshot = stable(&[
        fmt,
        &hash(bytes),
        &opts.project,
        &opts.scope,
        &encode(&map)?,
    ]);
    let mut collector = Collector {
        base: Component {
            snapshot,
            asset: opts.project.clone(),
            product: String::new(),
            platform: "unknown".into(),
            version: None,
            observed_at: at,
            collected_at: at,
            coverage: "complete".into(),
            ecosystem: String::new(),
            purl: None,
            arch: String::new(),
            distro: String::new(),
            branch: String::new(),
            scope: if opts.scope.is_empty() {
                "source".into()
            } else {
                opts.scope.clone()
            },
            dependency: "unknown".into(),
            path: vec![],
            original_ref: String::new(),
            license: None,
            dependencies: vec![],
            critical: false,
            conditions: vec![],
        },
        parsed: Parsed::default(),
        seen: HashMap::new(),
    };
    let text = std::str::from_utf8(bytes)
        .map_err(|_| err("invalid_encoding"))?
        .trim_start_matches('\u{feff}');
    match fmt {
        "device_csv" => {
            let mut data = csv::ReaderBuilder::new()
                .trim(csv::Trim::All)
                .from_reader(text.as_bytes());
            let headers = data.headers().map_err(|_| err("invalid_csv"))?;
            if headers.iter().collect::<HashSet<_>>().len() != headers.len() {
                return Err(err("duplicate_column"));
            }
            for (i, row) in data.deserialize::<BTreeMap<String, String>>().enumerate() {
                if i >= MAX_ROWS {
                    return Err(err("too_many_items"));
                }
                let c = row
                    .map_err(|_| err("invalid_row"))
                    .and_then(|v| collector.device(&serde_json::to_value(v)?, opts));
                collector.add(i + 2, c)?;
            }
        }
        "device_json" => {
            let raw: Value = decode(text)?;
            let rows = raw
                .as_array()
                .or_else(|| raw["devices"].as_array())
                .ok_or_else(|| err("invalid_inventory"))?;
            if rows.len() > MAX_ROWS {
                return Err(err("too_many_items"));
            }
            for (i, row) in rows.iter().enumerate() {
                collector.add(i + 1, collector.device(row, opts))?;
            }
        }
        "cyclonedx" | "spdx" => collector.bom(&decode(text)?, fmt == "cyclonedx")?,
        "npm_lock" => collector.locks(&decode(text)?, fmt)?,
        "cargo_lock" | "uv_lock" => {
            let data: toml::Value = toml::from_str(text).map_err(|_| err("invalid_toml"))?;
            collector.locks(&serde_json::to_value(data)?, fmt)?;
        }
        _ => return Err(err("unsupported_format")),
    }
    Ok(collector.parsed)
}
