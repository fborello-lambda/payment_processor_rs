use actix_web::web;

pub mod get;
pub mod post;
use get::{get_dispatch, get_dispatch_with_param, get_methods};
use post::{post_dispatch, post_methods};

const API_VERSION: &str = "v1";

// https://actix.rs/docs/application#configure
pub fn api_config(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api")
            .service(
                web::scope("/get")
                    .route("", web::get().to(get_methods))
                    .route("/{method}", web::get().to(get_dispatch))
                    .route("/{method}/{param}", web::get().to(get_dispatch_with_param)),
            )
            .service(
                web::scope("/post")
                    .route("", web::get().to(post_methods))
                    .route("/{method}", web::post().to(post_dispatch)),
            ),
    );
}
