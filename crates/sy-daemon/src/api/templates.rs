//! Prompt templates (spec 0026).

use std::sync::Arc;

use serde_json::Value;
use sy_core::app_store::Template;
use sy_core::ports::StoreError;
use sy_protocol::{
    Empty, PromptTemplate, RpcError, TemplateListParams, TemplateListResult, TemplateRef,
    TemplateSaveParams,
};

use super::projects::project_id;
use super::{invalid, stores};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;

fn dto(t: &Template) -> PromptTemplate {
    PromptTemplate {
        id: t.id.clone(),
        project_id: sy_protocol::ProjectId(t.project_id.to_string()),
        name: t.name.clone(),
        body: t.body.clone(),
        variables: t.variables.clone(),
        updated_at: t.updated_at,
    }
}

pub async fn list(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: TemplateListParams = params(raw)?;
    let stores = stores(engine)?;
    let list = stores
        .app
        .list_templates(p.project_id.as_ref().map(project_id).transpose()?)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&TemplateListResult {
        templates: list.iter().map(dto).collect(),
    })
}

pub async fn save(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: TemplateSaveParams = params(raw)?;
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(invalid("a template name is 1 to 80 characters"));
    }
    if p.body.trim().is_empty() || p.body.len() > 100 * 1024 {
        return Err(invalid("a template's prompt is 1 byte to 100 KiB"));
    }
    if p.template_id
        .as_ref()
        .is_some_and(|id| !id.starts_with("tpl_"))
    {
        return Err(invalid("not a template id"));
    }
    let project = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    let variables = sy_core::templates::variables(&p.body);
    let saved = stores
        .app
        .save_template(&project, p.template_id, name, &p.body, &variables)
        .await
        .map_err(|e| match e {
            StoreError::ProjectExists => {
                invalid(format!("this project already has a template named {name}"))
            }
            other => store_error(&other),
        })?;
    ok(&dto(&saved))
}

pub async fn delete(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: TemplateRef = params(raw)?;
    let stores = stores(engine)?;
    stores
        .app
        .delete_template(&p.template_id)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&Empty {})
}
