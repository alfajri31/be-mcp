use axum::{
    Router, middleware,
    routing::{get, post},
};
use tower_http::services::ServeDir;

use crate::controllers::{health_controller, mcp_controller, web_controller};

use crate::middleware::auth_middleware::require_bearer;

use crate::controllers::oauth_metadata_controller;

use crate::controllers::oauth_token_controller;

use crate::controllers::oauth_authorize_controller;
use crate::controllers::oauth_callback_controller;

use crate::app_state::AppState;

pub fn app_routes(app_state: AppState) -> Router {
    //route yang pake middleware (authorization)
    let mcp_routes = Router::new()
        .route("/mcp", post(mcp_controller::handle_mcp))
        .route("/health", get(health_controller::health))
        .route_layer(middleware::from_fn_with_state(
            app_state.pool.clone(),
            require_bearer,
        ));

    //route yang tidak menggunakan middleware
    Router::new()
        .route("/", get(web_controller::index))
        .nest_service("/static", ServeDir::new("static"))
        .merge(mcp_routes)
        .route(
            "/.well-known/oauth-authorization-server",
            get(oauth_metadata_controller::authorization_server_metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(oauth_metadata_controller::protected_resource_metadata),
        )
        .route("/token", post(oauth_token_controller::token))
        .route("/authorize", get(oauth_authorize_controller::authorize))
        .route("/authorize/login", post(oauth_authorize_controller::login))
        .route("/callback", get(oauth_callback_controller::callback))
        .with_state(app_state)
}
