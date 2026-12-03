//! 角色库：管理员维护的村民模板，所有小镇共用一份。存储与校验沿用 host::library，
//! 这里只把它的只读/写入操作包成管理员 HTTP 接口。
use crate::error::ApiError;
use crate::http::{Request, Response};
use crate::App;
use host::library::{render_persona, Library};
use protocol::{ResidentTemplate, TemplateFields};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

pub(crate) struct LibraryStore {
    /// 随应用发布的内置模板目录（只读）
    builtin: PathBuf,
    /// 用户目录里的自定义模板；None 表示本次运行不落盘
    custom: Option<PathBuf>,
    /// 读取-修改-写回全程互斥，避免并发管理请求互相覆盖
    lock: Mutex<()>,
}

impl LibraryStore {
    pub(crate) fn new(app: &host::application::Application) -> Self {
        Self {
            builtin: PathBuf::from(&app.resident_library_path),
            custom: app.custom_library_path.as_deref().map(PathBuf::from),
            lock: Mutex::new(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn load(&self) -> Result<Library, ApiError> {
        Ok(Library::load(&self.builtin, self.custom.as_deref(), &[])?)
    }

    /// 全部模板（含已归档的，管理员要能恢复），按姓名再按编号排序。
    pub(crate) fn list(&self) -> Result<Vec<ResidentTemplate>, ApiError> {
        let _guard = self.lock();
        let library = self.load()?;
        let mut templates: Vec<ResidentTemplate> = library.all().cloned().collect();
        templates.sort_by(|a, b| {
            a.fields
                .name
                .cmp(&b.fields.name)
                .then_with(|| a.template_id.cmp(&b.template_id))
        });
        Ok(templates)
    }

    /// 模板与由它渲染出的人设 markdown；找不到时 404。
    pub(crate) fn get(&self, template_id: &str) -> Result<(ResidentTemplate, String), ApiError> {
        let _guard = self.lock();
        let library = self.load()?;
        let template = library
            .get(template_id)
            .cloned()
            .ok_or_else(|| ApiError::new(404, "角色模板不存在"))?;
        let persona = render_persona(&template.fields);
        Ok((template, persona))
    }

    pub(crate) fn save(
        &self,
        template_id: Option<&str>,
        expected_version: Option<u64>,
        fields: TemplateFields,
    ) -> Result<ResidentTemplate, ApiError> {
        let _guard = self.lock();
        let mut library = self.load()?;
        Ok(library.save(template_id, expected_version, fields)?)
    }

    pub(crate) fn archive(
        &self,
        template_id: &str,
        expected_version: u64,
        archived: bool,
    ) -> Result<ResidentTemplate, ApiError> {
        let _guard = self.lock();
        let mut library = self.load()?;
        Ok(library.archive(template_id, expected_version, archived)?)
    }
}

fn not_found() -> ApiError {
    ApiError::new(404, "操作不存在")
}

/// `/api/admin/library` 下的路由；管理员校验在 auth::admin_api 里已做。
pub(crate) fn admin_api(app: &App, req: &Request, rest: &str) -> Result<Response, ApiError> {
    let rest = rest.strip_prefix("/library").unwrap_or(rest);
    match (req.method.as_str(), rest) {
        ("GET" | "HEAD", "") => Ok(Response::json(
            200,
            &json!({ "templates": app.library.list()? }),
        )),
        ("GET" | "HEAD", path) => {
            let id = one_id(path)?;
            let (template, persona) = app.library.get(id)?;
            Ok(Response::json(
                200,
                &json!({ "template": template, "persona": persona }),
            ))
        }
        ("POST", "") => {
            let body = crate::routes::body(req)?;
            // 没有 template_id 是新建；有就是修改，必须带当前版本
            let template_id = match body.get("template_id") {
                None | Some(Value::Null) => None,
                Some(Value::String(id)) if id.trim().is_empty() => {
                    return Err(ApiError::bad("模板编号不能为空"))
                }
                Some(Value::String(id)) => Some(id.as_str()),
                Some(_) => return Err(ApiError::bad("模板编号无效")),
            };
            let expected_version = body.get("expected_version").and_then(Value::as_u64);
            let fields: TemplateFields = body
                .get("fields")
                .cloned()
                .ok_or_else(|| ApiError::bad("缺少角色字段"))
                .and_then(|value| {
                    serde_json::from_value(value)
                        .map_err(|e| ApiError::bad(format!("角色字段无效：{e}")))
                })?;
            let template = app.library.save(template_id, expected_version, fields)?;
            Ok(Response::json(200, &json!({ "template": template })))
        }
        ("POST", path) => {
            let path = path.strip_prefix('/').unwrap_or(path);
            let Some((id, "archive")) = path.split_once('/') else {
                return Err(not_found());
            };
            if id.is_empty() {
                return Err(ApiError::bad("模板编号不能为空"));
            }
            let body = crate::routes::body(req)?;
            let expected_version = body
                .get("expected_version")
                .and_then(Value::as_u64)
                .ok_or_else(|| ApiError::bad("缺少模板版本"))?;
            let archived = body
                .get("archived")
                .and_then(Value::as_bool)
                .ok_or_else(|| ApiError::bad("缺少归档状态"))?;
            let template = app.library.archive(id, expected_version, archived)?;
            Ok(Response::json(200, &json!({ "template": template })))
        }
        _ => Err(not_found()),
    }
}

/// URL 里的一级模板编号：不允许为空或再带路径。
fn one_id(path: &str) -> Result<&str, ApiError> {
    let id = path.strip_prefix('/').ok_or_else(not_found)?;
    if id.is_empty() {
        return Err(ApiError::bad("模板编号不能为空"));
    }
    if id.contains('/') {
        return Err(not_found());
    }
    Ok(id)
}
