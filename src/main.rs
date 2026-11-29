#![allow(deprecated)]
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::error::Error;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let a: Vec<String> = env::args().skip(1).collect();
    if a.len() < 2 { return Err("usage: fastinclude <project.vcxproj> <file|folder|file, file..|folder, folder..>".into()); }
    let proj = r#try!(fs::canonicalize(&a[0]).map_err(|e| format!("{}: {}", a[0], e)));
    let base = proj.parent().unwrap().to_path_buf();
    let bc: Vec<_> = base.components().collect();
    let mut files: Vec<PathBuf> = Vec::new();
    for x in &a[1..] {
        let mut st = vec![r#try!(fs::canonicalize(x).map_err(|e| format!("{}: {}", x, e)))];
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
    let mut skip = 0;
    for f in files {
        let e = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let k = match &e[..] {"cpp" | "c" | "cc" | "cxx" | "cppm" | "ixx" => "ClCompile","h" | "hpp" | "hxx" | "hh" | "inl" | "ipp" | "tpp" => "ClInclude", "rc" => "ResourceCompile", "natvis" => "Natvis", "vcxproj" | "filters" | "user" | "sln" | "obj" | "pdb" | "ilk" | "exe" | "dll" | "lib" | "idb" | "pch" | "iobj" | "ipdb" | "tmp" => continue, _ => "None",};
        let tc: Vec<_> = f.components().collect();
        let n = bc.iter().zip(&tc).take_while(|&(u, v)| u.as_os_str().to_string_lossy().to_lowercase() == v.as_os_str().to_string_lossy().to_lowercase()).count();
        let mut rp = if n == 0 { f.clone() } else { PathBuf::new() };
        if n > 0 {
            for _ in n..bc.len() { rp.push(".."); }
            for c in &tc[n..] { rp.push(c.as_os_str()); }
        }
        let r = rp.to_string_lossy().replace('/', "\\").trim_left_matches("\\\\?\\").to_string();
        if !have.insert(r.to_lowercase()) { skip += 1; continue; }
        let d = r.rfind('\\').map(|i| r[..i].to_string()).filter(|d| !d.starts_with("..") && !d.contains(':'));
        let er = r.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;");
        let ed = d.as_ref().map(|d| d.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;"));
        add.push((r, k, d, er, ed));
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