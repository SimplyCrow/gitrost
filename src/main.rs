use axum::{
    http::StatusCode,
    routing::get,
    response::{Html, IntoResponse},
    extract::Path,
    Router,
};

use std::sync::atomic::{
    AtomicI32,
    Ordering
};

use std::fmt::Write;
use askama::Template;


#[derive(Default)]
struct Repository {
    path: String,
    commit_count: usize,
}

impl Repository {
    fn new(path: &String, commit_count: usize) -> Repository {
        Repository {path: path.clone(), commit_count: commit_count}
    }
}

#[derive(Template)]
#[template(path = "main.html")]
struct MainTemplate
{
    repositories: Vec<Repository>,
}

impl MainTemplate {
    fn new() -> MainTemplate {
        MainTemplate {repositories: Vec::new()}
    }
}

static TOTAL_404: AtomicI32 = AtomicI32::new(0);
static REPOSITORIES: std::sync::OnceLock<Vec<std::path::PathBuf>> = std::sync::OnceLock::new();

fn get_commit_count(path: &std::path::Path) -> Option<usize>
{
    let repo = git2::Repository::open(path).ok()?;
    let mut walk = repo.revwalk().ok()?;
    walk.push_head().ok()?;
    Some(walk.count())
}

async fn get_index() -> Html<String>
{
    //let mut html = String::from(
    //    "<!DOCTYPE html>
    //     <html>
    //     <head>
    //     </head>
    //     <body>
    //        <h1> Repositories </h1>\n");

    //if let Some(repositories) = REPOSITORIES.get() {
    //    for directory in repositories {
    //        if let Some(count) = get_commit_count(directory) {
    //            let _ = write!(html, "<h3>{}: Commit count {}</h3>\n", directory.display(), count);
    //        }
    //    }
    //}

    //html.push_str("</body>\n</html>");

    let mut site = MainTemplate::new();

    if let Some(repositories) = REPOSITORIES.get() {
        for directory in repositories {
            if let Some(count) = get_commit_count(directory) {
                let path = directory.clone().into_os_string().into_string();
                if let Ok(path) = path {
                    println!("Added repo {} {}", path, count);
                    site.repositories.push(Repository::new(&path, count));
                } else {
                    println!("Added repo Unknown Path {}", count);
                    site.repositories.push(Repository::new(&"Unknown path".to_string(), count));
                }
            }
        }
    }

    let html = site.render();

    match html  {
        Ok(html) => {
            Html(html)
        }
        Err(e) => {
            Html(format!("<h1> Internal server error {} </h1>", e))
        }
    }
}

async fn get_repo(Path((author, project)): Path<(String, String)>) -> String
{
    "Nothing".to_string()
}

async fn get_file(uri: axum::http::Uri) -> impl IntoResponse
{
    let path = uri.path();
    let relative_path = path.strip_prefix('/').unwrap_or(path);
    let mut real_path = std::path::PathBuf::from(relative_path);
    if real_path.components().any(|c| c == std::path::Component::ParentDir) {
        return (StatusCode::BAD_REQUEST, Html(format!("<h1> 400: What are you trying? I have your IP. </h1>"))).into_response();
    }

    real_path.set_extension("html");

    real_path = std::path::PathBuf::from("./root").join(real_path);

    println!("Requests: {}", real_path.display());
    if let Ok(file_string) = std::fs::read_to_string(&real_path) {
        Html(file_string).into_response()
    } else {
        (StatusCode::NOT_FOUND, Html(format!("<h1> 404: FILE {} NOT FOUND. TOTAL: {}</h1>", real_path.display(), TOTAL_404.fetch_add(1, Ordering::SeqCst)))).into_response()
    }
}

fn dump_directory(path: std::path::PathBuf) -> Result<Vec<std::path::PathBuf>, &'static str>
{
    match std::fs::read_dir(&path) {
        Err(_) => Err("Could not read path"),
        Ok(directory) => Ok(directory.flatten()
            .map(|d| d.path().join(".git"))
            .filter(|p| std::fs::exists(p).unwrap_or(false))
            .collect())
    }
}

#[tokio::main]
async fn main()
{
    let mut path = std::path::PathBuf::new();
    path.push("/home/simply/dev/adventure/");
    if let Ok(directories) = dump_directory(path) {
        REPOSITORIES.set(directories).expect("Failed to initialize Repository list");
        for directory in REPOSITORIES.get().unwrap() {
            println!("Found git repository {}", directory.display());
        }
        println!("Total: {}", REPOSITORIES.get().unwrap().len())
    }

     let app = Router::new()
         .route("/",      get(get_index))
         .route("/{author}/{project}", get(get_repo))
         .fallback(get_file);
     let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
     axum::serve(listener, app).await.unwrap();
}
