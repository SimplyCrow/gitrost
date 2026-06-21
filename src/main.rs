use axum::{
    http::StatusCode,
    routing::get,
    response::{Html, IntoResponse},
    extract::{
        State,
        Path
    },
    Router,
};
use axum::http::{
    Uri
};

use axum::response::{
    Response
};

use std::sync::{
    RwLock,
    Arc,
};

use std::sync::atomic::{
    AtomicI32,
    Ordering
};

use std::path::{
    self,
};

use pulldown_cmark::{
    Parser,
    Options
};

use askama::Template;

enum AppError {
    NotFound,
    InternalError(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response
    {
        match self {
            AppError::NotFound => {
                (StatusCode::NOT_FOUND, Html("<h1>404 not found</h1>")).into_response()
            }
            AppError::InternalError(msg) => {
                (StatusCode::NOT_FOUND, Html(format!("<h1>500 INTERNAL ERROR: {}</h1>", msg))).into_response()
            }
        }
    }
}

#[derive(Default, Clone)]
struct Repository {
    path: path::PathBuf,
    owner: String,
    repository: String,
    branches: Vec<String>,
    commit_count: usize,
}

struct AppState {
    repositories: RwLock<Vec<Repository>>,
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

#[derive(Template)]
#[template(path = "repository.html")]
struct RepoTemplate<'a>
{
    repository: &'a Repository,
    current_branch: String,
    current_path: path::PathBuf,
    tree: Vec<String>,
}

#[derive(Template)]
#[template(path = "commits.html")]
struct CommitsTemplate<'a>
{
    repository: &'a Repository,
    current_branch: String,
    commits: Vec<String>,
}

static TOTAL_404: AtomicI32 = AtomicI32::new(0);

fn get_head_name(path: &std::path::Path) -> Option<String>
{
    let repo = git2::Repository::open(path).ok()?;
    let branch = repo.head().ok()?;
    Some(branch.shorthand().ok()?.to_string())
}

fn get_commit_count(path: &std::path::Path) -> Option<usize>
{
    let repo = git2::Repository::open(path).ok()?;
    let mut walk = repo.revwalk().ok()?;
    walk.push_head().ok()?;
    Some(walk.count())
}

fn get_commits(path: &std::path::Path, branch: &String) -> Option<Vec<String>>
{
    let repo = git2::Repository::open(path).ok()?;
    let branch = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let mut walk = repo.revwalk().ok()?;
    walk.push(branch.get().target()?).ok()?;

    let options = Options::empty();

    let mut commits = Vec::new();
    for commit in walk {
        let commit = commit.ok()?;
        let commit_msg = repo.find_commit(commit).ok()?.message().ok()?.to_string();
        let parser = Parser::new_ext(commit_msg.as_str(), options);
        let mut html_output = String::new();
        pulldown_cmark::html::push_html(&mut html_output, parser);
        commits.push(html_output);
    }
    Some(commits)
}

fn get_tree(path: &std::path::Path, branch: &String) -> Option<Vec<String>>
{
    let repo = git2::Repository::open(path).ok()?;
    let branch = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let head_tree = branch.get().peel_to_tree().ok()?;

    let mut tree = Vec::new();
    for element in head_tree.iter() {
        if let Ok(name) = element.name() {
            if element.kind().unwrap_or(git2::ObjectType::Blob) == git2::ObjectType::Tree {
                tree.push(name.to_string() + "/");
            } else {
                tree.push(name.to_string());
            }
        }
    }
    Some(tree)
}

fn is_path_file(git_path: &std::path::Path, branch: &String, file_path: &std::path::Path) -> Option<bool>
{
    if file_path.as_os_str().is_empty() {
        return None;
    }

    let repo = git2::Repository::open(git_path).ok()?;
    let branch = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let head_tree = branch.get().peel_to_tree().ok()?;
    let path_item_res = head_tree.get_path(file_path);

    if !path_item_res.is_ok() {
        println!("Could not resolve path {}", file_path.display());
        return None;
    }

    let path_item = path_item_res.unwrap();
    if path_item.kind().unwrap_or(git2::ObjectType::Blob) == git2::ObjectType::Blob {
        return Some(true);
    }
    None
}

fn get_file_content(git_path: &std::path::Path, branch: &String, file_path: &std::path::Path) -> Option<String>
{
    if file_path.as_os_str().is_empty() {
        return None;
    }

    let repo = git2::Repository::open(git_path).ok()?;
    let branch = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let head_tree = branch.get().peel_to_tree().ok()?;
    let path_item_res = head_tree.get_path(file_path);

    if !path_item_res.is_ok() {
        println!("Could not resolve path {}", file_path.display());
        return None;
    }

    let path_item = path_item_res.unwrap();
    if path_item.kind().unwrap_or(git2::ObjectType::Blob) == git2::ObjectType::Blob {
        let blob = path_item.to_object(&repo).ok()?.peel_to_blob().ok()?;
        return Some(std::str::from_utf8(blob.content()).ok()?.to_string());
    }
    None
}

fn get_tree_path(git_path: &std::path::Path, branch: &String, file_path: &std::path::Path) -> Option<Vec<String>>
{
    if file_path.as_os_str().is_empty() {
        return get_tree(git_path, branch);
    }

    let repo = git2::Repository::open(git_path).ok()?;
    let branch = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let head_tree = branch.get().peel_to_tree().ok()?;
    let path_item_res = head_tree.get_path(file_path);

    if !path_item_res.is_ok() {
        println!("Could not resolve path {}", file_path.display());
        return None;
    }

    let path_item = path_item_res.unwrap();
    if path_item.kind().unwrap_or(git2::ObjectType::Blob) == git2::ObjectType::Blob {
        return Some(vec![path_item.name().ok()?.to_string()]);
    }

    let tree_object = path_item.to_object(&repo).ok()?.peel_to_tree().ok()?;
    let mut tree = Vec::new();
    for element in tree_object.iter() {
        if let Ok(name) = element.name() {
            if element.kind().unwrap_or(git2::ObjectType::Blob) == git2::ObjectType::Tree {
                tree.push(name.to_string() + "/");
            } else {
                tree.push(name.to_string());
            }
        }
    }
    Some(tree)
}

fn get_branches(git_path: &std::path::Path) -> Option<Vec<String>>
{
    let repo = git2::Repository::open(git_path).ok()?;
    let mut branches = Vec::new();
    for element in repo.branches(Some(git2::BranchType::Local)).ok()? {
        let element = element.ok()?.0;
        if let Ok(name) = element.name() {
            branches.push(name?.to_string());
        }
    }
    Some(branches)
}

fn get_repository_name(path: &std::path::PathBuf) -> Option<&str>
{
    path.components()
        .filter_map(|c| {
            if let std::path::Component::Normal(os_str) = c {
                os_str.to_str()
            } else {
                None
            }
        })
        .rev()
        .nth(1)
}

async fn get_index(State(state): State<Arc<AppState>>) -> Response
{
    let mut site = MainTemplate::new();

    for repository in state.repositories.read().unwrap().clone() {
        site.repositories.push(repository.clone());
    }

    let html = site.render();

    match html  {
        Ok(html) => {
            Html(html).into_response()
        }
        Err(e) => {
            Html(format!("<h1> Internal server error {} </h1>", e)).into_response()
        }
    }
}

async fn get_repo(
    Path((author, repository)): Path<(String, String)>,
    State(state): State<Arc<AppState>>
) -> Result<Response, AppError>
{
    if author != "simply" {
        return Err(AppError::NotFound);
    }

    let repositories = state.repositories.read().unwrap();
    let repository = repositories.iter().find(|&r| r.owner == author && r.repository == repository);
    if let Some(repository) = repository {
        let default_branch = get_head_name(&repository.path).ok_or(AppError::NotFound)?;
        if let Some(tree) = get_tree(&std::path::Path::new(&repository.path), &default_branch) {
            let template = RepoTemplate {
                repository: repository,
                current_branch: default_branch,
                current_path: path::PathBuf::from(""),
                tree: tree
            };
            if let Ok(html) = template.render() {
                return Ok(Html(html).into_response());
            } else {
                return Err(AppError::InternalError("Could not render html".to_string()));
            }
        } else {
            return Err(AppError::InternalError("Could not get tree".to_string()));
        }
    }

    return Err(AppError::InternalError("Could not get repository".to_string()));
}

async fn get_repo_tree(
    Path((query_author, query_repository, query_tail)): Path<(String, String, String)>,
    State(state): State<Arc<AppState>>
) -> Result<Response, AppError>
{
    let (query_branch, query_entry_path) = query_tail
        .split_once('/')
        .map(|(b, p)| (b.to_string(), p.to_string()))
        .unwrap_or_else(||
            (if query_tail.is_empty() { "main".to_string() } else { query_tail },
            "".to_string()));

    if query_author != "simply" {
        return Err(AppError::InternalError("Wrong user".to_string()));
    }

    println!("Tried to query repo {}/{} branch {} path {}", query_author, query_repository, query_branch, query_entry_path);

    let repo = {
        let repositories = state.repositories.read().unwrap();
        repositories.iter()
            .find(|&r| r.owner == query_author && r.repository == query_repository)
            .map(|r| r.clone())
            .ok_or(AppError::NotFound)?
    };

    let entry_path = path::Path::new(&query_entry_path);

    if is_path_file(&repo.path, &query_branch, entry_path).is_some() {
            let content = get_file_content(&repo.path,
                &query_branch,
                &entry_path
            ).unwrap_or_else(|| "Could not open file".to_string());
            let escaped_content = html_escape::encode_safe(&content);
            let html = format!("<!DOCTYPE html><html><head></head><body><pre>{}</pre></body</html>", escaped_content);
            return Ok(Html(html).into_response());
    }

    let tree = get_tree_path(&repo.path, &query_branch, entry_path)
        .ok_or(AppError::NotFound)?;

    let template = RepoTemplate {
        repository: &repo,
        current_branch: query_branch,
        current_path: path::PathBuf::from(entry_path),
        tree: tree
    };

    let html = template.render()
        .map_err(|e| AppError::InternalError(e.to_string()))?;

    Ok(Html(html).into_response())
}

async fn get_repo_commits(
    Path((query_author, query_repository, query_branch)): Path<(String, String, String)>,
    State(state): State<Arc<AppState>>
) -> Result<Response, AppError>
{
    if query_author != "simply" {
        return Err(AppError::InternalError("Wrong user".to_string()));
    }

    println!("Tried to query repo commits {}/{} branch {}", query_author, query_repository, query_branch);

    let repo = {
        let repositories = state.repositories.read().unwrap();
        repositories.iter()
            .find(|&r| r.owner == query_author && r.repository == query_repository)
            .map(|r| r.clone())
            .ok_or(AppError::NotFound)?
    };

    let commits = get_commits(&repo.path, &query_branch).ok_or(AppError::NotFound)?;

    let template = CommitsTemplate {
        repository: &repo,
        current_branch: query_branch,
        commits: commits,
    };

    let html = template.render()
        .map_err(|e| AppError::InternalError(e.to_string()))?;

    Ok(Html(html).into_response())
}

async fn get_main_repo_commits(
    Path((query_author, query_repository)): Path<(String, String)>,
    State(state): State<Arc<AppState>>
) -> Result<Response, AppError>
{
    if query_author != "simply" {
        return Err(AppError::InternalError("Wrong user".to_string()));
    }

    let repo = {
        let repositories = state.repositories.read().unwrap();
        repositories.iter()
            .find(|&r| r.owner == query_author && r.repository == query_repository)
            .map(|r| r.clone())
            .ok_or(AppError::NotFound)?
    };

    let query_branch = get_head_name(&repo.path).ok_or(AppError::NotFound)?;

    get_repo_commits(
        Path((query_author, query_repository, query_branch)),
        State(state)
    ).await
}

async fn read_file(path: &mut std::path::PathBuf) -> Response
{
    path.set_extension("html");
    *path = std::path::PathBuf::from("./root").join(&mut *path);
    println!("Requests: {}", path.display());
    if let Ok(file_string) = std::fs::read_to_string(&mut *path) {
        return Html(file_string).into_response();
    }
    if let Ok(file_string) = std::fs::read_to_string("./root/not_found.html") {
        return Html(file_string).into_response();
    }
    (StatusCode::NOT_FOUND, Html(format!("<h1> 404: FILE {} NOT FOUND. TOTAL: {}</h1>", path.display(), TOTAL_404.fetch_add(1, Ordering::SeqCst)))).into_response()
}

async fn get_file(uri: Uri) -> Response
{
    let path = uri.path();
    let relative_path = path.strip_prefix('/').unwrap_or(path);
    let mut real_path = std::path::PathBuf::from(relative_path);
    if real_path.components().any(|c| c == std::path::Component::ParentDir) {
        return read_file(&mut std::path::PathBuf::from("not_found.html")).await;
    }
    read_file(&mut real_path).await
}

fn dump_directory(path: &std::path::PathBuf) -> Result<Vec<std::path::PathBuf>, &'static str>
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
    let mut base_path = std::path::PathBuf::new();
    base_path.push("/home/simply/dev/adventure");
    let mut repositories = Vec::<Repository>::new();
    if let Ok(directories) = dump_directory(&base_path) {
        for directory in directories {
            if let Some(count) = get_commit_count(&directory) {
                let path = directory.clone().into_os_string().into_string();
                if let Ok(path) = path {
                    println!("Found repo {} {}", path, count);
                    let repository = get_repository_name(&directory).unwrap_or("no_repository");
                    let branches = get_branches(&path::Path::new(&path)).unwrap();
                    repositories.push(Repository {
                        owner: "simply".to_string(),
                        repository: repository.to_string(),
                        branches: branches,
                        path: path::PathBuf::from(path),
                        commit_count: count
                    });
                } else {
                    println!("Error at Path {}", count);
                }
            } else {
                println!("Could not get commit count {}", directory.display());
            }
        }
    }

    let shared_state = Arc::new(AppState {
        repositories: RwLock::new(repositories),
    });

    let app = Router::new()
        .route("/",      get(get_index))
        .route("/{author}/{repository}", get(get_repo))
        .route("/{author}/{repository}/", get(get_repo))
        .route("/{author}/{repository}/tree", get(get_repo))
        .route("/{author}/{repository}/tree/", get(get_repo))
        .route("/{author}/{repository}/tree/{*tail}", get(get_repo_tree))
        .route("/{author}/{repository}/commits", get(get_main_repo_commits))
        .route("/{author}/{repository}/commits/", get(get_main_repo_commits))
        .route("/{author}/{repository}/commits/{branch}", get(get_repo_commits))
        .route("/{author}/{repository}/commits/{branch}/", get(get_repo_commits))
        .fallback(get_file)
        .with_state(shared_state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Lisiting at port 3000");
    axum::serve(listener, app).await.unwrap();
}
