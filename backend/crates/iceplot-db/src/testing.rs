//! Disposable databases for tests.
//!
//! Set `ICEPLOT_TEST_DATABASE_URL` to a server where the user may create databases,
//! for example `postgres://iceplot@127.0.0.1:5432/postgres` (see `docker-compose.yml`).
//! Each [`TestDb`] is a fresh copy of a migrated template, so tests run in parallel
//! without seeing each other's rows, and the copy is dropped when the value is.

#![allow(clippy::expect_used)] // Test support: failing loudly is the point.

use std::sync::atomic::{AtomicU32, Ordering};

use tokio_postgres::{Config, NoTls};

use crate::{Db, fingerprint};

/// Names the variable holding the admin connection string.
pub const ENV: &str = "ICEPLOT_TEST_DATABASE_URL";

/// A fresh, migrated database that is dropped with this value.
#[derive(Debug)]
pub struct TestDb {
    pub db: Db,
    name: String,
    admin: Config,
}

static NEXT: AtomicU32 = AtomicU32::new(0);

fn admin_config() -> Config {
    let url = std::env::var(ENV).unwrap_or_else(|_| {
        panic!(
            "{ENV} is not set. Database tests need PostgreSQL: run `docker compose up -d db` \
             and set {ENV}=postgres://iceplot:iceplot@127.0.0.1:5432/postgres"
        )
    });
    url.parse()
        .unwrap_or_else(|e| panic!("{ENV} is not a valid connection string: {e}"))
}

async fn admin_client(config: &Config) -> tokio_postgres::Client {
    let (client, connection) = config
        .connect(NoTls)
        .await
        .unwrap_or_else(|e| panic!("cannot connect with {ENV}: {e}"));
    tokio::spawn(connection);
    client
}

impl TestDb {
    pub async fn new() -> Self {
        let admin = admin_config();
        let client = admin_client(&admin).await;
        let template = format!("iceplot_template_{}", &fingerprint()[..16]);

        // Build the template once per set of migrations, whichever test gets here
        // first; the advisory lock keeps concurrent test processes from racing.
        client
            .execute("SELECT pg_advisory_lock(7357)", &[])
            .await
            .expect("lock");
        let exists = client
            .query_opt("SELECT 1 FROM pg_database WHERE datname = $1", &[&template])
            .await
            .expect("look up template")
            .is_some();
        if !exists {
            let building = format!("{template}_building");
            // CREATE and DROP DATABASE refuse to run in a transaction, so each goes
            // alone rather than in one (implicitly transactional) batch.
            for sql in [
                format!("DROP DATABASE IF EXISTS {building} WITH (FORCE)"),
                format!("CREATE DATABASE {building}"),
            ] {
                client.batch_execute(&sql).await.expect("create template");
            }
            let mut config = admin.clone();
            config.dbname(&building);
            let db = Db::connect_with(config, 1).expect("template pool");
            db.migrate().await.expect("migrate template");
            drop(db);
            client
                .batch_execute(&format!(
                    "ALTER DATABASE {building} WITH ALLOW_CONNECTIONS false;
                     SELECT pg_terminate_backend(pid) FROM pg_stat_activity
                     WHERE datname = '{building}';
                     ALTER DATABASE {building} RENAME TO {template}"
                ))
                .await
                .expect("publish template");
        }
        let name = format!(
            "iceplot_test_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        for sql in [
            format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"),
            format!("CREATE DATABASE {name} TEMPLATE {template}"),
        ] {
            client
                .batch_execute(&sql)
                .await
                .expect("create test database");
        }
        client
            .execute("SELECT pg_advisory_unlock(7357)", &[])
            .await
            .expect("unlock");

        let mut config = admin.clone();
        config.dbname(&name);
        let db = Db::connect_with(config, 4).expect("test pool");
        Self { db, name, admin }
    }

    /// The database's name, for tests that connect to it directly.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// A direct connection, for tests that inspect or tamper with tables.
    pub async fn client(&self) -> tokio_postgres::Client {
        let mut config = self.admin.clone();
        config.dbname(&self.name);
        admin_client(&config).await
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        // Drop runs outside any async context guarantee, so use a short-lived
        // runtime on its own thread.
        let admin = self.admin.clone();
        let name = std::mem::take(&mut self.name);
        let dropped = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime");
            runtime.block_on(async {
                let client = admin_client(&admin).await;
                client
                    .batch_execute(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
                    .await
            })
        })
        .join();
        if !matches!(dropped, Ok(Ok(()))) {
            eprintln!("could not drop a test database; it will be replaced next run");
        }
    }
}
