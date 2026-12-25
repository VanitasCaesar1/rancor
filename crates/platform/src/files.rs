//! Finding files through the index Windows already keeps. Nothing is indexed here.
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Files and folders under the user's profile whose name contains every word of `query`.
pub fn search(query: &str, max: usize) -> Result<Vec<Hit>> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.replace(['"', '*', '(', ')', ':'], "")).filter(|w| !w.is_empty()).collect();
    let Some(home) = std::env::var_os("USERPROFILE").filter(|_| !words.is_empty()) else { return Ok(vec![]) };
    let filter = words.iter().map(|w| format!("System.FileName:~=\"{w}\"")).collect::<Vec<_>>().join(" AND ");
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(home.as_os_str()))?.join()?;
    let found = dir.CreateItemQueryWithOptions(&o)?;
    let mut hits = vec![];
    // What programs keep for themselves can be most of what there is, so it may take a few pages to get past it.
    for page in 0..6 {
        let items = found.GetItemsAsync(page * PAGE, PAGE)?.join()?;
        let last = items.Size()? < PAGE;
        for i in items {
            let (Ok(name), Ok(path)) = (i.Name(), i.Path()) else { continue };
            let path = path.to_string();
            if !path.is_empty() && !hidden(&path, &home.to_string_lossy()) {
                hits.push(Hit { name: name.to_string(), path, folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) });
            }
            if hits.len() >= max {
                return Ok(hits);
            }
        }
        if last {
            break;
        }
    }
    Ok(hits)
}
const PAGE: u32 = 60;

/// In a folder that belongs to programs rather than to the user: settings, parts of other programs, what a compiler made.
fn hidden(path: &str, home: &str) -> bool {
    let low = path.strip_prefix(home).unwrap_or(path).to_lowercase();
    let mut dirs: Vec<&str> = low.split('\\').filter(|d| !d.is_empty()).collect();
    dirs.pop();
    dirs.iter().any(|d| d.starts_with('.') || matches!(*d, "appdata" | "node_modules" | "__pycache__" | "site-packages"))
        || dirs.windows(2).any(|w| w[0] == "target" && matches!(w[1], "debug" | "release"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_programs_keep_is_not_offered() {
        let hidden = |p: &str| super::hidden(&format!(r"C:\Users\Ann\{p}"), r"C:\Users\Ann");
        for p in [r"AppData\Local\a.txt", r"web\Node_Modules\x\a.js", r".cargo\a", r"r\target\release\a.exe"] {
            assert!(hidden(p), "{p}");
        }
        for p in [r"Documents\a.txt", r"web\node_modules", r"web\.env", r"target\plan.docx"] {
            assert!(!hidden(p), "{p}");
        }
        // The name of the user has no say in it.
        assert!(!super::hidden(r"C:\Users\.ann\a.txt", r"C:\Users\.ann"));
    }
}
