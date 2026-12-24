use super::addr::{AdapterKind, AddressPolicy};
use super::auth::{generate_token, hash_token, verify_token};
use super::remote::remote_update_allowed;
use super::staging;
use std::net::Ipv4Addr;
use std::path::PathBuf;

#[test]
fn lan_upload_paths_reject_traversal() {
    let root = PathBuf::from("/tmp/lan-batch");
    assert!(staging::resolve_staged_path(&root, "../x.stl").is_err());
}

#[test]
fn lan_meta_patch_policy() {
    assert!(remote_update_allowed("a.stl", "a.stl", Some(1), Some(1)));
    assert!(!remote_update_allowed("a.stl", "b.stl", Some(1), Some(1)));
}

#[test]
fn lan_print_status_token_hash() {
    let token = generate_token();
    let hash = hash_token(&token);
    assert!(verify_token(&token, &hash));
}

#[test]
fn lan_cgnat_policy() {
    let ip = Ipv4Addr::new(100, 64, 0, 1);
    assert_eq!(super::addr::classify_ipv4(ip), AddressPolicy::AllowedCgnatVpnOnly);
    assert!(super::addr::address_allowed_on_adapter(ip, AdapterKind::Vpn, false));
    assert!(!super::addr::address_allowed_on_adapter(ip, AdapterKind::Ethernet, false));
}