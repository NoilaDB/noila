//! Tests of saved connections and groups (T2.5).

use tempfile::TempDir;

use crate::{
    ConnectionFields, ConnectionRecord, DATABASE_FILE_NAME, Error, GroupRecord, SshFields, Storage,
};

/// A change that makes a value invalid.
type Change = Box<dyn Fn(&mut ConnectionFields)>;

fn open() -> (TempDir, Storage) {
    let dir = TempDir::new().unwrap();
    let storage = Storage::open(&dir.path().join(DATABASE_FILE_NAME)).unwrap();
    (dir, storage)
}

fn fields(name: &str) -> ConnectionFields {
    ConnectionFields {
        group_id: None,
        name: name.to_owned(),
        color: None,
        production: false,
        engine: "mysql".to_owned(),
        host: "localhost".to_owned(),
        port: 3306,
        user: "root".to_owned(),
        database: None,
        tls_mode: "preferred".to_owned(),
        tls_ca_file: None,
        tls_client_cert_file: None,
        password_secret: None,
        client_key_secret: None,
        ssh: None,
    }
}

fn ssh_with_password() -> SshFields {
    SshFields {
        host: "bastion.example.test".to_owned(),
        port: 22,
        user: "ops".to_owned(),
        auth: "password".to_owned(),
        password_secret: Some("0123456789abcdef0123456789abcdef".to_owned()),
        key_secret: None,
        passphrase_secret: None,
    }
}

/// A change to the tunnel of a connection that has one.
fn ssh_change(change: impl Fn(&mut SshFields) + 'static) -> Change {
    Box::new(move |fields| {
        let mut ssh = ssh_with_password();
        change(&mut ssh);
        fields.ssh = Some(ssh);
    })
}

fn is_row_id(id: &str) -> bool {
    id.len() == 32
        && id
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

#[test]
fn groups_are_listed_by_name_and_get_random_ids() {
    let (_dir, storage) = open();
    let staging = storage.create_group("Staging").unwrap();
    let analytics = storage.create_group("Analytics").unwrap();

    assert!(is_row_id(&staging.id) && is_row_id(&analytics.id));
    assert_ne!(staging.id, analytics.id);
    assert_eq!(storage.groups().unwrap(), vec![analytics, staging]);
}

#[test]
fn group_names_are_unique_ignoring_case() {
    let (_dir, storage) = open();
    let staging = storage.create_group("Staging").unwrap();
    let other = storage.create_group("Other").unwrap();

    assert!(matches!(
        storage.create_group("staging"),
        Err(Error::GroupNameTaken { name }) if name == "staging"
    ));
    assert!(matches!(
        storage.rename_group(&other.id, "STAGING"),
        Err(Error::GroupNameTaken { .. })
    ));
    // A group keeps its own name in another case.
    assert_eq!(
        storage.rename_group(&staging.id, "STAGING").unwrap().name,
        "STAGING"
    );
    assert_eq!(storage.groups().unwrap().len(), 2);
}

#[test]
fn renaming_or_deleting_an_unknown_group_fails() {
    let (_dir, storage) = open();
    let unknown = "0123456789abcdef0123456789abcdef";
    assert!(matches!(
        storage.rename_group(unknown, "Name"),
        Err(Error::GroupNotFound { id }) if id == unknown
    ));
    assert!(matches!(
        storage.delete_group(unknown),
        Err(Error::GroupNotFound { .. })
    ));
}

#[test]
fn deleting_a_group_keeps_its_connections_outside_any_group() {
    let (_dir, storage) = open();
    let group = storage.create_group("Staging").unwrap();
    let mut grouped = fields("Orders");
    grouped.group_id = Some(group.id.clone());
    let saved = storage.create_connection(&grouped).unwrap();

    storage.delete_group(&group.id).unwrap();

    assert!(storage.groups().unwrap().is_empty());
    let after = storage.connection(&saved.id).unwrap().unwrap();
    assert_eq!(after.fields.group_id, None);
    assert_eq!(after.fields.name, "Orders");
}

#[test]
fn a_connection_keeps_every_field() {
    let (_dir, storage) = open();
    let group = storage.create_group("Ishlab chiqarish").unwrap();
    let all = ConnectionFields {
        group_id: Some(group.id),
        name: "Buxoro — склад 🙂".to_owned(),
        color: Some("purple".to_owned()),
        production: true,
        engine: "mysql".to_owned(),
        host: "2001:db8::10".to_owned(),
        port: 65535,
        user: "o'qituvchi".to_owned(),
        database: Some("dokon".to_owned()),
        tls_mode: "verify_ca".to_owned(),
        tls_ca_file: Some(r"C:\Users\me\certs\ca.pem".to_owned()),
        tls_client_cert_file: Some("/home/me/client.pem".to_owned()),
        password_secret: Some("0123456789abcdef0123456789abcdef".to_owned()),
        client_key_secret: Some("abcdefabcdefabcdefabcdefabcdefab".to_owned()),
        ssh: Some(SshFields {
            host: "bastion.example.test".to_owned(),
            port: 2222,
            user: "ops".to_owned(),
            auth: "private_key".to_owned(),
            password_secret: None,
            key_secret: Some("1111111111111111aaaaaaaaaaaaaaaa".to_owned()),
            passphrase_secret: Some("2222222222222222bbbbbbbbbbbbbbbb".to_owned()),
        }),
    };

    let saved = storage.create_connection(&all).unwrap();

    assert!(is_row_id(&saved.id));
    assert_eq!(saved.fields, all);
    assert_eq!(storage.connection(&saved.id).unwrap(), Some(saved.clone()));
    assert_eq!(storage.connections().unwrap(), vec![saved]);
}

#[test]
fn a_tunnel_is_added_changed_and_removed() {
    let (_dir, storage) = open();
    let direct = storage.create_connection(&fields("Orders")).unwrap();
    assert_eq!(direct.fields.ssh, None);

    let with_password = ConnectionFields {
        ssh: Some(ssh_with_password()),
        ..fields("Orders")
    };
    storage
        .update_connection(&direct.id, &with_password)
        .unwrap();
    assert_eq!(
        storage.connection(&direct.id).unwrap().unwrap().fields,
        with_password
    );

    let with_key = ConnectionFields {
        ssh: Some(SshFields {
            auth: "private_key".to_owned(),
            password_secret: None,
            key_secret: Some("1111111111111111aaaaaaaaaaaaaaaa".to_owned()),
            passphrase_secret: None,
            ..ssh_with_password()
        }),
        ..fields("Orders")
    };
    storage.update_connection(&direct.id, &with_key).unwrap();
    assert_eq!(
        storage.connection(&direct.id).unwrap().unwrap().fields,
        with_key
    );

    storage
        .update_connection(&direct.id, &fields("Orders"))
        .unwrap();
    assert_eq!(
        storage.connection(&direct.id).unwrap().unwrap().fields.ssh,
        None
    );
}

#[test]
fn connections_are_listed_by_name() {
    let (_dir, storage) = open();
    let b = storage.create_connection(&fields("Beta")).unwrap();
    let a = storage.create_connection(&fields("Alpha")).unwrap();
    let names: Vec<String> = storage
        .connections()
        .unwrap()
        .into_iter()
        .map(|record| record.fields.name)
        .collect();
    assert_eq!(names, ["Alpha", "Beta"]);
    assert_ne!(a.id, b.id);
}

#[test]
fn updating_replaces_every_field() {
    let (_dir, storage) = open();
    let group = storage.create_group("Staging").unwrap();
    let saved = storage.create_connection(&fields("Before")).unwrap();
    let mut changed = fields("After");
    changed.group_id = Some(group.id);
    changed.color = Some("red".to_owned());
    changed.production = true;
    changed.port = 3307;
    changed.database = Some("shop".to_owned());
    changed.password_secret = Some("0123456789abcdef0123456789abcdef".to_owned());

    let updated = storage.update_connection(&saved.id, &changed).unwrap();

    assert_eq!(
        updated,
        ConnectionRecord {
            id: saved.id.clone(),
            fields: changed.clone(),
        }
    );
    assert_eq!(storage.connection(&saved.id).unwrap(), Some(updated));

    // And back to the empty values.
    let cleared = fields("After");
    storage.update_connection(&saved.id, &cleared).unwrap();
    assert_eq!(
        storage.connection(&saved.id).unwrap().unwrap().fields,
        cleared
    );
}

#[test]
fn updating_or_deleting_an_unknown_connection_fails() {
    let (_dir, storage) = open();
    let unknown = "0123456789abcdef0123456789abcdef";
    assert!(matches!(
        storage.update_connection(unknown, &fields("Name")),
        Err(Error::ConnectionNotFound { id }) if id == unknown
    ));
    assert!(matches!(
        storage.delete_connection(unknown),
        Err(Error::ConnectionNotFound { .. })
    ));
    assert_eq!(storage.connection(unknown).unwrap(), None);
}

#[test]
fn deleting_a_connection_removes_only_it() {
    let (_dir, storage) = open();
    let first = storage.create_connection(&fields("First")).unwrap();
    let second = storage.create_connection(&fields("Second")).unwrap();

    storage.delete_connection(&first.id).unwrap();

    assert_eq!(storage.connection(&first.id).unwrap(), None);
    assert_eq!(storage.connections().unwrap(), vec![second]);
}

#[test]
fn a_connection_in_an_unknown_group_is_refused() {
    let (_dir, storage) = open();
    let unknown = "0123456789abcdef0123456789abcdef";
    let mut grouped = fields("Orders");
    grouped.group_id = Some(unknown.to_owned());

    assert!(matches!(
        storage.create_connection(&grouped),
        Err(Error::GroupNotFound { id }) if id == unknown
    ));
    let saved = storage.create_connection(&fields("Orders")).unwrap();
    assert!(matches!(
        storage.update_connection(&saved.id, &grouped),
        Err(Error::GroupNotFound { .. })
    ));
    assert!(storage.connections().unwrap()[0].fields.group_id.is_none());
}

#[test]
fn the_table_refuses_values_outside_its_constraints() {
    let (_dir, storage) = open();
    let cases: Vec<(&str, Change)> = vec![
        ("an empty name", Box::new(|f| f.name = String::new())),
        (
            "a name with spaces around it",
            Box::new(|f| f.name = " Orders".to_owned()),
        ),
        (
            "a name of 101 characters",
            Box::new(|f| f.name = "ж".repeat(101)),
        ),
        (
            "an unknown color",
            Box::new(|f| f.color = Some("black".to_owned())),
        ),
        ("an empty engine", Box::new(|f| f.engine = String::new())),
        ("an empty host", Box::new(|f| f.host = String::new())),
        ("port 0", Box::new(|f| f.port = 0)),
        ("an empty user", Box::new(|f| f.user = String::new())),
        (
            "an empty database",
            Box::new(|f| f.database = Some(String::new())),
        ),
        (
            "an unknown TLS mode",
            Box::new(|f| f.tls_mode = "verify-full".to_owned()),
        ),
        (
            "an empty CA file",
            Box::new(|f| f.tls_ca_file = Some(String::new())),
        ),
        (
            "a password that is not a secret ID",
            Box::new(|f| f.password_secret = Some("hunter2".to_owned())),
        ),
        (
            "a secret ID in capitals",
            Box::new(|f| f.password_secret = Some("0123456789ABCDEF0123456789ABCDEF".to_owned())),
        ),
        (
            "a client key that is not a secret ID",
            Box::new(|f| f.client_key_secret = Some("-----BEGIN PRIVATE KEY-----".to_owned())),
        ),
        (
            "an empty SSH host",
            ssh_change(|ssh| ssh.host = String::new()),
        ),
        ("SSH port 0", ssh_change(|ssh| ssh.port = 0)),
        (
            "an empty SSH user",
            ssh_change(|ssh| ssh.user = String::new()),
        ),
        (
            "an unknown SSH login method",
            ssh_change(|ssh| ssh.auth = "keyboard_interactive".to_owned()),
        ),
        (
            "an SSH password that is not a secret ID",
            ssh_change(|ssh| ssh.password_secret = Some("hunter2".to_owned())),
        ),
        (
            "an SSH key with the password method",
            ssh_change(|ssh| ssh.key_secret = Some("1111111111111111aaaaaaaaaaaaaaaa".to_owned())),
        ),
        (
            "an SSH password with the key method",
            ssh_change(|ssh| ssh.auth = "private_key".to_owned()),
        ),
        (
            "a passphrase without a key",
            ssh_change(|ssh| {
                ssh.auth = "private_key".to_owned();
                ssh.password_secret = None;
                ssh.passphrase_secret = Some("2222222222222222bbbbbbbbbbbbbbbb".to_owned());
            }),
        ),
    ];
    for (case, change) in cases {
        let mut refused = fields("Orders");
        change(&mut refused);
        assert!(
            matches!(storage.create_connection(&refused), Err(Error::Sqlite(_))),
            "{case} should be refused"
        );
    }
    assert!(storage.connections().unwrap().is_empty());
    for name in ["", " Staging", &"g".repeat(101)] {
        assert!(
            matches!(storage.create_group(name), Err(Error::Sqlite(_))),
            "group name {name:?} should be refused"
        );
    }
    assert_eq!(storage.groups().unwrap(), Vec::<GroupRecord>::new());
}

#[test]
fn a_half_set_tunnel_is_refused_by_the_table() {
    let (_dir, storage) = open();
    let saved = storage.create_connection(&fields("Orders")).unwrap();
    // Through SQL, past the struct that keeps the four settings together.
    for (case, assignment) in [
        ("a host alone", "ssh_host = 'bastion.example.test'"),
        (
            "no login method",
            "ssh_host = 'bastion.example.test', ssh_port = 22, ssh_user_name = 'ops'",
        ),
        (
            "a method without a host",
            "ssh_port = 22, ssh_user_name = 'ops', ssh_auth = 'password'",
        ),
        (
            "a secret without a tunnel",
            "ssh_password_secret = '0123456789abcdef0123456789abcdef'",
        ),
    ] {
        let result = storage.lock().execute(
            &format!("UPDATE connections SET {assignment} WHERE id = ?1"),
            [&saved.id],
        );
        assert!(result.is_err(), "{case} should be refused");
    }
    assert_eq!(
        storage.connection(&saved.id).unwrap().unwrap().fields.ssh,
        None
    );
}
