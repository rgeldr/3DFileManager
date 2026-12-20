    #[test]
    fn query_files_untagged_only_excludes_tagged_rows() {
        let (dir, db) = scratch_db("untagged-filter");
        let tagged = db.insert_file("t.stl", "t.stl", "stl", 1, "sha-t", 1, None, None).unwrap();
        let plain = db.insert_file("p.stl", "p.stl", "stl", 1, "sha-p", 1, None, None).unwrap();
        db.set_tags(tagged, &["x".into()]).unwrap();
        let rows = db
            .query_files(FileQuery {
                folder: FolderFilter::All,
                query: "",
                creator: "",
                tag: "",
                tag_ids: &[],
                tag_match: TagMatch::Any,
                exts: &[],
                sort: "name",
                sort_direction: "asc",
                limit: None,
                offset: 0,
                untagged_only: true,
                print_filter: PrintFilter::All,
            })
            .unwrap();
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        assert_eq!(ids, vec![plain]);
        let _ = std::fs::remove_dir_all(&dir);
    }