#![allow(deprecated)]
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::error::Error;
use std::hash::{Hash, Hasher};
use std::path::{Component, PathBuf};
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let mut a: Vec<String> = env::args().skip(1).collect();
    let exclude = a.iter().any(|x| x == "-e");
    a.retain(|x| x != "-e");
    if a.len() < 2 { return Err("usage: fastinclude [-e] <project.vcxproj> <file|folder|file, file..|folder, folder..>".into()); }
    let proj = r#try!(fs::canonicalize(&a[0]).map_err(|e| format!("{}: {}", a[0], e)));
    let base = proj.parent().unwrap().to_path_buf();
    let bc: Vec<_> = base.components().collect();
    let mut files: Vec<PathBuf> = Vec::new();
    for x in &a[1..] {
        let cp = match fs::canonicalize(x) {
            Ok(p) => p,
            Err(e) if !exclude => return Err(format!("{}: {}", x, e).into()),
            Err(_) => {
                let cd = r#try!(env::current_dir());
                let mut ab = if PathBuf::from(x).is_absolute() { PathBuf::new() } else { cd };
                for c in PathBuf::from(x).components() { match c { Component::ParentDir => { ab.pop(); } Component::CurDir => {} _ => ab.push(c.as_os_str()) } }
                let mut tail = Vec::new();
                while !ab.exists() { match ab.file_name() { Some(n) => { tail.push(n.to_owned()); ab.pop(); } None => break } }
                let mut full = fs::canonicalize(&ab).unwrap_or(ab);
                for n in tail.iter().rev() { full.push(n); }
                full
            }
        };
        if exclude { files.push(cp); continue; }
        let mut st = vec![cp];
        while let Some(p) = st.pop() {
            if !p.is_dir() { files.push(p); continue; }
            if let Ok(rd) = fs::read_dir(&p) {
                for y in rd.filter_map(|y| y.ok()) {
                    let t = match y.file_type() { Ok(t) => t, Err(_) => continue };
                    if t.is_symlink() { continue; }
                    if t.is_dir() { if !y.file_name().to_string_lossy().starts_with('.') { st.push(y.path()); } } else { files.push(y.path()); }
                }
            }
        }
    }
    files.sort();
    let mut pt = r#try!(fs::read_to_string(&proj));
    let pnl = if pt.contains("\r\n") { "\r\n" } else { "\n" };
    let mut have = HashSet::new();
    for p in pt.split("Include=\"").skip(1) {
        if let Some(i) = p.find('"') { have.insert(p[..i].replace("&amp;", "&").replace('/', "\\").to_lowercase()); }
    }
    let fpath = PathBuf::from(format!("{}.filters", proj.display()));
    let mut ft = fs::read_to_string(&fpath).ok();
    let mut hf = HashSet::new();
    if let Some(ref t) = ft {
        for p in t.split("Include=\"").skip(1) {
            if let Some(i) = p.find('"') { hf.insert(p[..i].replace("&amp;", "&").replace('/', "\\").to_lowercase()); }
        }
    }
    let mut add = Vec::new();
    let mut rs: Vec<String> = Vec::new();
    let mut skip = 0;
    for f in files {
        let e = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let k = match &e[..] {"cpp" | "c" | "cc" | "cxx" | "cppm" | "ixx" => "ClCompile","h" | "hpp" | "hxx" | "hh" | "inl" | "ipp" | "tpp" => "ClInclude", "rc" => "ResourceCompile", "natvis" => "Natvis", "vcxproj" | "filters" | "user" | "sln" | "obj" | "pdb" | "ilk" | "exe" | "dll" | "lib" | "idb" | "pch" | "iobj" | "ipdb" | "tmp" => if exclude { "None" } else { continue }, _ => "None",};
        let tc: Vec<_> = f.components().collect();
        let n = bc.iter().zip(&tc).take_while(|&(u, v)| u.as_os_str().to_string_lossy().to_lowercase() == v.as_os_str().to_string_lossy().to_lowercase()).count();
        let mut rp = if n == 0 { f.clone() } else { PathBuf::new() };
        if n > 0 {
            for _ in n..bc.len() { rp.push(".."); }
            for c in &tc[n..] { rp.push(c.as_os_str()); }
        }
        let r = rp.to_string_lossy().replace('/', "\\").trim_left_matches("\\\\?\\").to_string();
        if exclude { rs.push(r.to_lowercase()); continue; }
        if !have.insert(r.to_lowercase()) { skip += 1; continue; }
        let d = r.rfind('\\').map(|i| r[..i].to_string()).filter(|d| !d.starts_with("..") && !d.contains(':'));
        let er = r.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;");
        let ed = d.as_ref().map(|d| d.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;"));
        add.push((r, k, d, er, ed));
    }
    if exclude {
        let tags = ["ClCompile", "ClInclude", "ResourceCompile", "Natvis", "None", "Image", "Text", "Midl", "FxCompile", "CustomBuild", "Manifest", "Xml", "Filter"];
        let mut cnt = 0;
        let mut docs = vec![&mut pt];
        if let Some(ref mut t) = ft { docs.push(t); }
        for (di, t) in docs.into_iter().enumerate() {
            for pass in 0..2 {
                let mut from = 0;
                loop {
                    let s = match t[from..].find("Include=\"") { Some(s) => from + s, None => break };
                    let vs = s + 9;
                    let ve = match t[vs..].find('"') { Some(e) => vs + e, None => break };
                    from = ve;
                    let vl = t[vs..ve].replace("&amp;", "&").replace('/', "\\").to_lowercase();
                    if !rs.iter().any(|r| vl == *r || vl.starts_with(&format!("{}\\", r))) { continue; }
                    let ts = match t[..s].rfind('<') { Some(i) => i, None => continue };
                    let name: String = t[ts + 1..].chars().take_while(|c| c.is_alphanumeric()).collect();
                    if !tags.contains(&&name[..]) || (name == "Filter") != (pass == 1) { continue; }
                    if name == "Filter" && t.contains(&format!("<Filter>{}</Filter>", &t[vs..ve])) { continue; }
                    let gt = match t[s..].find('>') { Some(i) => s + i, None => break };
                    let mut te = gt + 1;
                    if !t[..gt].ends_with('/') {
                        let close = format!("</{}>", name);
                        te = match t[gt..].find(&close) { Some(i) => gt + i + close.len(), None => continue };
                    }
                    let b = t.as_bytes();
                    let (mut ls, mut le) = (ts, te);
                    while ls > 0 && (b[ls - 1] == b' ' || b[ls - 1] == b'\t') { ls -= 1; }
                    while le < b.len() && (b[le] == b' ' || b[le] == b'\t') { le += 1; }
                    if (ls == 0 || b[ls - 1] == b'\n') && (le >= b.len() || b[le] == b'\r' || b[le] == b'\n') {
                        if t[le..].starts_with("\r\n") { le += 2; } else if t[le..].starts_with('\n') { le += 1; }
                    } else { ls = ts; le = te; }
                    t.replace_range(ls..le, "");
                    from = ls;
                    if pass == 0 && di == 0 { cnt += 1; }
                }
            }
            let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
            *t = t.replace(&format!("  <ItemGroup>{n}  </ItemGroup>{n}", n = nl), "");
        }
        if cnt == 0 { println!("nothing to exlcude"); return Ok(()); }
        r#try!(fs::write(&proj, pt));
        if let Some(t) = ft { r#try!(fs::write(&fpath, t)); }
        println!("excluded {}", cnt);
        return Ok(());
    }
    if add.is_empty() { println!("nothing to add, {} already in project", skip); return Ok(()); }
    let mut g = BTreeMap::new();
    for e in &add { g.entry(e.1).or_insert_with(Vec::new).push(e); }
    let mut b = String::new();
    for (k, l) in &g {
        b += &format!("  <ItemGroup>{}", pnl);
        for e in l { b += &format!("    <{} Include=\"{}\" />{}", k, e.3, pnl); }
        b += &format!("  </ItemGroup>{}", pnl);
    }
    let i = r#try!(pt.rfind("</Project>").ok_or("no </Project> tag"));
    let pre = if pt[..i].ends_with('\n') { "" } else { pnl };
    pt.insert_str(i, &format!("{}{}", pre, b));
    if let Some(ref mut t) = ft {
        let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
        let mut defs = BTreeSet::new();
        for e in &add {
            if let Some(ref d) = e.2 {
                let mut acc = String::new();
                for part in d.split('\\') {
                    if !acc.is_empty() { acc.push('\\'); }
                    acc.push_str(part);
                    if !hf.contains(&acc.to_lowercase()) { defs.insert(acc.clone()); }
                }
            }
        }
        let mut fb = String::new();
        if !defs.is_empty() {
            fb += &format!("  <ItemGroup>{}", nl);
            for d in &defs {
                let l = d.to_lowercase();
                let (mut h1, mut h2) = (DefaultHasher::new(), DefaultHasher::new());
                l.hash(&mut h1);
                (&l, 1u8).hash(&mut h2);
                let (x, y) = (h1.finish(), h2.finish());
                fb += &format!("    <Filter Include=\"{}\">{n}      <UniqueIdentifier>{{{:08x}-{:04x}-{:04x}-{:04x}-{:012x}}}</UniqueIdentifier>{n}    </Filter>{n}", d.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;"), x >> 32, (x >> 16) & 0xffff, x & 0xffff, (y >> 48) & 0xffff, y & 0xffff_ffff_ffff, n = nl);
            }
            fb += &format!("  </ItemGroup>{}", nl);
        }
        for (k, l) in &g {
            let mut it = String::new();
            for e in l {
                if hf.contains(&e.0.to_lowercase()) { continue; }
                match e.4 {
                    Some(ref d) => it += &format!("    <{k} Include=\"{}\">{n}      <Filter>{}</Filter>{n}    </{k}>{n}", e.3, d, k = k, n = nl),
                    None => it += &format!("    <{} Include=\"{}\" />{}", k, e.3, nl),
                }
            }
            if !it.is_empty() { fb += &format!("  <ItemGroup>{n}{}  </ItemGroup>{n}", it, n = nl); }
        }
        if !fb.is_empty() {
            let i = r#try!(t.rfind("</Project>").ok_or("no </Project> tag"));
            let pre = if t[..i].ends_with('\n') { "" } else { nl };
            t.insert_str(i, &format!("{}{}", pre, fb));
        }
    }
    r#try!(fs::write(&proj, pt));
    if let Some(t) = ft { r#try!(fs::write(&fpath, t)); }
    println!("added {}, skipped {}", add.len(), skip);
    Ok(())
}
