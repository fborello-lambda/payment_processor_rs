use actix_cors::Cors;
use actix_web::{App, HttpResponse, HttpServer, middleware::Logger, web};
use env_logger::Env;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;

mod api;
use api::api_config;
use api::post::new_client::ClientData;

struct User {
    client_data: ClientData,
    balance: Decimal,
}

type Db = Mutex<HashMap<u64, User>>;

// Not implementing Clone for AppState like in the docs.
pub struct AppState {
    db: Db,
    current_user_counter: AtomicU64,
    current_files_counter: AtomicU64,
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // https://actix.rs/docs/middleware#logging
    env_logger::init_from_env(Env::default().default_filter_or("info"));

    // https://actix.rs/docs/extractors#application-state-extractor
    let app_state = web::Data::new(AppState {
        db: Mutex::new(HashMap::new()),
        current_user_counter: AtomicU64::new(0),
        current_files_counter: AtomicU64::new(0),
    });

    // help from the compiler:
    // to force the closure to take ownership of `app_state`
    // (and any other referenced variables), use the `move` keyword
    HttpServer::new(move || {
        App::new()
            // Using it for development, it has to be configured properly for production use.
            // I'm using a Proxmox VM with a simple port forwarding,
            // and it was throwing CORS errors when trying to access the API from the host machine.
            .wrap(Cors::permissive())
            .wrap(Logger::default())
            .app_data(app_state.clone()) // clone the Arc(app_state), not the inner AppState
            .configure(api_config)
            .route(
                "/",
                web::get().to(|| async {
                    HttpResponse::Ok().body(
                        "Server Up!. Go to /api/get or /api/post to list the available methods.",
                    )
                }),
            )
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
