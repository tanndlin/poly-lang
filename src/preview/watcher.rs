use std::{
    collections::HashSet,
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher, recommended_watcher};

use crate::{
    codegen::Aabb, compile_file, diagnostic::Style, preview::Message, source_map::SourceMap,
};

/// Saving a file can cause several events, so wait until there are none for this long
const SETTLE_TIME: Duration = Duration::from_millis(50);

/// What the window needs to draw an object
pub struct Model {
    pub name: Option<String>,
    pub sdf: String,
    pub bounds: Aabb,
}

/// Compiles the program at `path`, and again each time that one of its files changes. Returns once
/// `send` does, or if the first compile fails
pub fn compile_on_change(path: &Path, style: &Style, send: impl Fn(Message) -> bool) {
    let mut sources = SourceMap::default();
    let mut result = load(path, &mut sources, style);
    if result.is_err() {
        send(Message::Compiled(result));
        return;
    }

    let mut files = match FileWatcher::new() {
        Ok(files) => Some(files),
        Err(e) => {
            eprintln!("{}", style.message(format!("could not watch files: {e}")));
            None
        }
    };
    loop {
        let failed = result.is_err();
        // Before sending, so that changes made from now on are noticed
        if let Some(files) = &mut files {
            files.watch(&sources, style);
        }
        if !send(Message::Compiled(result)) {
            return;
        }

        let Some(files) = &files else { return };
        // After an error, a file that couldn't be imported may now exist, so always try again
        while files.wait_for_event() && !failed && !is_changed(&sources) {}
        sources = SourceMap::default();
        result = load(path, &mut sources, style);
    }
}

fn load(path: &Path, sources: &mut SourceMap, style: &Style) -> Result<Vec<Model>, String> {
    // The compiler still panics on what it doesn't support yet, which shouldn't end the preview
    let result = catch_unwind(AssertUnwindSafe(|| compile_file(path, sources, style)));
    let objects = result.unwrap_or_else(|_| Err(style.message("the compiler crashed")))?;
    Ok(objects
        .into_iter()
        .map(|object| Model {
            name: object.name,
            sdf: object.sdf.to_wgsl(),
            bounds: object.sdf.bounds,
        })
        .collect())
}

/// Whether any of the files are different from when they were compiled
fn is_changed(sources: &SourceMap) -> bool {
    sources
        .files()
        .iter()
        .any(|file| fs::read_to_string(&file.path).ok().as_ref() != Some(&file.text))
}

struct FileWatcher {
    watcher: RecommendedWatcher,
    events: Receiver<notify::Result<Event>>,
    folders: HashSet<PathBuf>,
}

impl FileWatcher {
    fn new() -> notify::Result<Self> {
        let (sender, events) = channel();
        Ok(Self {
            watcher: recommended_watcher(sender)?,
            events,
            folders: HashSet::new(),
        })
    }

    /// Watches the folders that the files are in. Many editors save by replacing the file, which
    /// would end a watch on the file itself
    fn watch(&mut self, sources: &SourceMap, style: &Style) {
        for file in sources.files() {
            let folder = match file.path.parent() {
                Some(folder) if folder != Path::new("") => folder,
                _ => Path::new("."),
            };
            if !self.folders.insert(folder.to_path_buf()) {
                continue;
            }
            if let Err(e) = self.watcher.watch(folder, RecursiveMode::NonRecursive) {
                let folder = folder.display();
                eprintln!(
                    "{}",
                    style.message(format!("could not watch {folder}: {e}"))
                );
            }
        }
    }

    /// Waits until a program may have changed
    fn wait_for_event(&self) -> bool {
        let is_program = |event: &notify::Result<Event>| {
            event.as_ref().is_ok_and(|event| {
                // Reading files can cause events too
                !event.kind.is_access()
                    && event
                        .paths
                        .iter()
                        .any(|path| path.extension().is_some_and(|e| e == "poly"))
            })
        };
        // The sender is in `self.watcher`, so this doesn't run out of events
        let found = self.events.iter().any(|event| is_program(&event));
        while self.events.recv_timeout(SETTLE_TIME).is_ok() {}
        found
    }
}

#[cfg(test)]
mod tests {
    use std::{env, process, sync::mpsc, thread};

    use super::*;

    #[test]
    fn recompiles_when_files_change() {
        let folder = env::temp_dir().join(format!("poly-lang-watcher-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let main = folder.join("main.poly");
        fs::write(&main, "export sphere(1);").unwrap();

        let (sender, messages) = mpsc::channel();
        let path = main.clone();
        thread::spawn(move || {
            compile_on_change(&path, &Style::new(false), |message| {
                sender.send(message).is_ok()
            });
        });
        let next = || {
            let Message::Compiled(result) = messages.recv_timeout(Duration::from_secs(10)).unwrap();
            result.map(|models| models[0].bounds.to_string())
        };

        assert_eq!(next().unwrap(), "(-1, -1, -1) to (1, 1, 1)");
        fs::write(&main, "export sphere(2);").unwrap();
        assert_eq!(next().unwrap(), "(-2, -2, -2) to (2, 2, 2)");
        // Errors and crashes don't stop it
        fs::write(&main, "export sphere(").unwrap();
        assert!(next().is_err());
        fs::write(&main, "for i in 0..3 {} export sphere(3);").unwrap();
        assert!(next().is_err());
        fs::write(&main, "export sphere(3);").unwrap();
        assert_eq!(next().unwrap(), "(-3, -3, -3) to (3, 3, 3)");
        // Nothing really changed
        fs::write(&main, "export sphere(3);").unwrap();
        assert!(messages.recv_timeout(Duration::from_millis(500)).is_err());

        drop(messages);
        fs::remove_dir_all(&folder).unwrap();
    }
}
