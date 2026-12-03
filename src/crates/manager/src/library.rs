//! 角色库：管理员维护的村民模板，所有小镇共用一份。存储与校验沿用 host::library，
//! 这里只把它的只读/写入操作包成管理员 HTTP 接口。
use crate::error::ApiError;
use crate::http::{Request, Response};
use crate::App;
use host::application::Application;
use host::library::{mock_generated, render_persona, tidy_generated, Library};
use protocol::{ResidentTemplate, TemplateFields};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// 一句话描述的字数上限，与小镇内建镇时「想改什么」一致。
const BRIEF_MAX_CHARS: usize = 300;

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

    /// 一句话描述生成一份村民字段，只填表不保存；mock 时用固定回复，不连模型。
    /// 固定回复模式不需要应用配置，`app` 传 None 即可。
    pub(crate) fn generate(
        &self,
        app: Option<&Application>,
        mock: bool,
        brief: &str,
    ) -> Result<TemplateFields, ApiError> {
        let brief = brief.trim();
        if brief.is_empty() || brief.chars().count() > BRIEF_MAX_CHARS {
            return Err(ApiError::bad(format!("描述须为 1–{BRIEF_MAX_CHARS} 字")));
        }
        let taken_names: Vec<String> = self
            .list()?
            .into_iter()
            .map(|template| template.fields.name.trim().to_owned())
            .collect();
        if mock {
            return mock_generated(brief, &taken_names).map_err(ApiError::from);
        }
        // 服务器统一一套模型密钥，沿用建镇时的服务商与凭据
        let app = app.ok_or_else(|| ApiError::bad("请先在首页的「设定」里连接一个模型"))?;
        let (target, _provider) = crate::creation::active_model(app)?;
        let prompt = agent::completion::template_prompt(brief, &taken_names, &[]);
        let text = host::llm::chat_completion(&target, &prompt)
            .map_err(|e| ApiError::bad(format!("模型请求失败：{e}")))?;
        generated_fields(&text)
    }
}

/// 模型回复 → 可保存的模板字段：解析失败、字段不合规都给出明确的中文原因。
fn generated_fields(text: &str) -> Result<TemplateFields, ApiError> {
    let fields = agent::completion::parse_template(text)
        .map_err(|e| ApiError::bad(format!("模型回复无法理解：{e}")))?;
    tidy_generated(fields).map_err(|e| ApiError::bad(format!("生成的角色不合规：{e}")))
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
        // 生成只有 POST；显式拦截，别把 "generate" 当成模板编号去查
        ("GET" | "HEAD", "/generate") => Err(not_found()),
        ("GET" | "HEAD", path) => {
            let id = one_id(path)?;
            let (template, persona) = app.library.get(id)?;
            Ok(Response::json(
                200,
                &json!({ "template": template, "persona": persona }),
            ))
        }
        // 只填表不保存；保存仍走下面的 POST /library
        ("POST", "/generate") => {
            let body = crate::routes::body(req)?;
            let brief = body
                .get("brief")
                .and_then(Value::as_str)
                .ok_or_else(|| ApiError::bad("请填写角色描述"))?;
            // 固定回复模式不读应用配置
            let config = if app.options.mock_llm {
                None
            } else {
                Some(crate::creation::load_app(&app.config)?)
            };
            let fields = app
                .library
                .generate(config.as_ref(), app.options.mock_llm, brief)?;
            Ok(Response::json(200, &json!({ "fields": fields })))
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

#[cfg(test)]
mod tests {
    use super::generated_fields;

    #[test]
    fn plain_text_without_json_is_an_error() {
        let error = generated_fields("好的，我给你编一个爱种花的邮差。").unwrap_err();
        assert_eq!(error.status, 400);
        assert!(!error.message.is_empty());
    }

    #[test]
    fn json_without_a_name_is_an_error() {
        let error = generated_fields("{\"intro\":\"没有名字\"}").unwrap_err();
        assert_eq!(error.status, 400);
        assert!(!error.message.is_empty());
    }
}
