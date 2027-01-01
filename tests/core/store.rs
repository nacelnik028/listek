use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use chrono::{NaiveDate, NaiveDateTime};
use listek::marks::{Mark, Pen};
use listek::store::*;
use tempfile::TempDir;

fn store() -> (TempDir, Store) {
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path().join("Lístek")).unwrap();
    (dir, store)
}

fn noon() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(12, 0, 0).unwrap()
}

/// Soubory přímo ve složce, bez podsložek.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn mark(start: usize, end: usize) -> Mark {
    Mark { start, end, pen: Pen::Yellow, seed: 3 }
}

fn set_age(path: &Path, seconds: u64) {
    let when = SystemTime::now() - Duration::from_secs(seconds);
    fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
}

#[test]
fn saved_note_survives_reopening() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    assert_eq!(s.save(&id, "Nákup\nmléko", &[mark(0, 5)]).unwrap(), Saved::Written);
    let again = Store::open(s.dir()).unwrap();
    assert_eq!(again.get(&id).unwrap().text, "Nákup\nmléko");
    assert_eq!(again.get(&id).unwrap().marks, [mark(0, 5)]);
}

#[test]
fn text_file_stays_plain() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "Nákup", &[mark(0, 5)]).unwrap();
    assert_eq!(files(s.dir()), ["2027-01-01 12.00.00.txt"]);
    assert_eq!(fs::read(s.dir().join(&id)).unwrap(), "Nákup".as_bytes());
}

#[test]
fn marks_alone_can_be_saved_and_removed() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "Nákup", &[]).unwrap();
    assert_eq!(s.save(&id, "Nákup", &[mark(0, 2)]).unwrap(), Saved::Written);
    assert_eq!(Store::open(s.dir()).unwrap().get(&id).unwrap().marks, [mark(0, 2)]);
    assert_eq!(s.save(&id, "Nákup", &[]).unwrap(), Saved::Written);
    assert!(Store::open(s.dir()).unwrap().get(&id).unwrap().marks.is_empty());
}

#[test]
fn ids_are_unique_and_carry_creation_time() {
    let (_tmp, mut s) = store();
    let a = s.new_id(noon());
    s.save(&a, "a", &[]).unwrap();
    let b = s.new_id(noon());
    assert_ne!(a, b);
    assert_eq!(Store::created(&a), Some(noon()));
    assert_eq!(Store::created(&b), Some(noon()));
    assert_eq!(Store::created("recept.txt"), None);
    assert_eq!(Store::created("ěščřžýáíéúů ěščřžýáíé.txt"), None);
}

#[test]
fn blank_text_never_overwrites_content() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    assert_eq!(s.save(&id, " \n", &[]).unwrap(), Saved::Unchanged);
    assert!(files(s.dir()).is_empty());
    s.save(&id, "důležité", &[]).unwrap();
    s.save(&id, "", &[]).unwrap();
    assert_eq!(fs::read_to_string(s.dir().join(&id)).unwrap(), "důležité");
}

#[test]
fn same_content_is_not_written_again() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "a", &[mark(0, 1)]).unwrap();
    assert_eq!(s.save(&id, "a", &[mark(0, 1)]).unwrap(), Saved::Unchanged);
}

#[test]
fn outside_change_is_kept_next_to_ours() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "původní", &[]).unwrap();
    fs::write(s.dir().join(&id), "změna odjinud").unwrap();
    let Saved::Conflict { new_id } = s.save(&id, "moje verze", &[mark(0, 4)]).unwrap() else {
        panic!("čekám konflikt")
    };
    assert_eq!(fs::read_to_string(s.dir().join(&id)).unwrap(), "změna odjinud");
    assert_eq!(s.get(&id).unwrap().text, "změna odjinud");
    assert_eq!(s.get(&new_id).unwrap().text, "moje verze");
    assert_eq!(s.get(&new_id).unwrap().marks, [mark(0, 4)]);
}

#[test]
fn touched_but_identical_file_is_not_a_conflict() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "text", &[]).unwrap();
    set_age(&s.dir().join(&id), 500);
    assert_eq!(s.save(&id, "text dál", &[]).unwrap(), Saved::Written);
}

#[test]
fn note_deleted_outside_is_written_back() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "a", &[]).unwrap();
    fs::remove_file(s.dir().join(&id)).unwrap();
    assert_eq!(s.save(&id, "ab", &[]).unwrap(), Saved::Written);
    assert_eq!(fs::read_to_string(s.dir().join(&id)).unwrap(), "ab");
}

#[test]
fn trash_can_be_undone_with_marks() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "a", &[mark(0, 1)]).unwrap();
    let t = s.trash(&id).unwrap();
    assert!(s.get(&id).is_none());
    assert_eq!(files(&s.dir().join("Koš")), [id.as_str()]);
    assert_eq!(s.restore(&t).unwrap(), id);
    assert_eq!(s.get(&id).unwrap().text, "a");
    assert_eq!(s.get(&id).unwrap().marks, [mark(0, 1)]);
    assert!(files(&s.dir().join("Koš")).is_empty());
}

#[test]
fn trash_never_overwrites_older_trash() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    for text in ["první", "druhá"] {
        s.save(&id, text, &[]).unwrap();
        s.trash(&id).unwrap();
    }
    assert_eq!(files(&s.dir().join("Koš")).len(), 2);
}

#[test]
fn refresh_picks_up_outside_edits_additions_and_deletions() {
    let (_tmp, mut s) = store();
    s.save("a.txt", "a", &[]).unwrap();
    s.save("b.txt", "b", &[]).unwrap();
    fs::write(s.dir().join("a.txt"), "a upravené").unwrap();
    fs::remove_file(s.dir().join("b.txt")).unwrap();
    fs::write(s.dir().join("c.txt"), "\u{feff}c\r\nd").unwrap();
    s.refresh().unwrap();
    assert_eq!(s.get("a.txt").unwrap().text, "a upravené");
    assert!(s.get("b.txt").is_none());
    assert_eq!(s.get("c.txt").unwrap().text, "c\nd");
}

#[test]
fn foreign_files_are_ignored_and_left_alone() {
    let (_tmp, mut s) = store();
    fs::write(s.dir().join("foto.jpg"), "x").unwrap();
    fs::write(s.dir().join("cp1250.txt"), [0x9e, 0x6c, 0x75]).unwrap();
    fs::write(s.dir().join("prázdný.txt"), "").unwrap();
    s.refresh().unwrap();
    assert!(s.notes().is_empty());
    assert_eq!(files(s.dir()).len(), 3);
}

#[test]
fn notes_are_sorted_from_last_changed() {
    let (_tmp, mut s) = store();
    for (name, age) in [("stará.txt", 300), ("nová.txt", 0), ("střední.txt", 100)] {
        fs::write(s.dir().join(name), name).unwrap();
        set_age(&s.dir().join(name), age);
    }
    s.refresh().unwrap();
    let order: Vec<&str> = s.notes().iter().map(|n| n.id.as_str()).collect();
    assert_eq!(order, ["nová.txt", "střední.txt", "stará.txt"]);
    s.save("stará.txt", "změna", &[]).unwrap();
    assert_eq!(s.notes()[0].id, "stará.txt");
}

#[test]
fn new_id_never_repeats_a_deleted_note() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    s.save(&id, "a", &[]).unwrap();
    s.trash(&id).unwrap();
    assert_ne!(s.new_id(noon()), id);
}

#[test]
fn empty_heading_is_not_worth_a_file() {
    let (_tmp, mut s) = store();
    let id = s.new_id(noon());
    assert_eq!(s.save(&id, "# \n[ ] ", &[]).unwrap(), Saved::Unchanged);
    assert!(files(s.dir()).is_empty());
}
