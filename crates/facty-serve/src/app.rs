use laravel::foundation::ApplicationBuilder;
use laravel::{Application, model};

use crate::http::middleware::example_middleware;
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_config(|config, env| {
            // The checkout this dashboard reads and edits. Read from the
            // application's environment so a test can point it at a throwaway
            // directory instead of the repository it is testing.
            config.set(crate::config::facty::Facty::from_env(env));
        })
        .with_migrations(migrations())
        // The panel at /admin registers its own routes, renderer and commands
        // (src/admin): a panel is a service provider, so the application adds it
        // rather than naming its routes.
        .with_providers(|providers| {
            providers.add(crate::admin::panel());
        })
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
