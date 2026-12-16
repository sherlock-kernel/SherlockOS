//! Presets of one's own (lot L-30): « Enregistrer comme modèle » keeps a sandbox as it is (its
//! disk committed to an image of the models', its settings) under a name; a sandbox made from it
//! starts from that disk with those settings. They are listed in `models.json` of the engine's
//! folder, beside the built-in presets, and removed with their image.

use serde::{Deserialize, Serialize};

use crate::engine::{Engine, State, container};
use crate::podman::{COMMIT, Failure, QUICK};
use crate::spec::{Owner, Spec};

/// The models' list, in the engine's folder.
const MODELS: &str = "models.json";
/// The images of the models: a repository of their own, apart from the snapshots'.
pub const IMAGES: &str = "localhost/sherlockos-model";
/// Models kept at most, and the characters of a name.
pub const MAX_MODELS: usize = 32;
pub const MAX_MODEL_NAME: usize = 60;

/// A model: its id (its image's name), the name it is shown with, the spec a sandbox of it
/// starts from (its image the model's own).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub spec: Spec,
    /// When it was saved, in seconds since 1970.
    pub made: i64,
}

/// The id of a model named `name`: its letters and digits in lowercase, `-` between, a letter
/// first; `-2`, `-3`… when taken.
pub fn model_id(name: &str, taken: &[String]) -> String {
    let mut id = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        match c {
            'a'..='z' | '0'..='9' => id.push(c),
            _ if !id.is_empty() && !id.ends_with('-') => id.push('-'),
            _ => {}
        }
    }
    let mut id: String = id.trim_end_matches('-').chars().take(24).collect();
    if !id.starts_with(|c: char| c.is_ascii_lowercase()) {
        id.insert_str(0, "modele-");
    }
    let id = id.trim_end_matches('-').to_owned();
    let mut free = id.clone();
    let mut n = 2;
    while taken.contains(&free) {
        free = format!("{id}-{n}");
        n += 1;
    }
    free
}

impl Engine {
    /// The models saved, the latest first; none when the list cannot be read.
    pub fn models(&self) -> Vec<Model> {
        let mut models: Vec<Model> = std::fs::read(self.data.join(MODELS))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        models.retain(|m| {
            m.spec.check().is_ok() && m.id.starts_with(|c: char| c.is_ascii_lowercase())
        });
        models.sort_by_key(|m| std::cmp::Reverse(m.made));
        models
    }

    pub(crate) fn write_models(&self, models: &[Model]) -> Result<(), Failure> {
        let io = |e: std::io::Error| Failure::Io(e.to_string());
        let text = serde_json::to_vec_pretty(models).map_err(|e| Failure::Io(e.to_string()))?;
        std::fs::create_dir_all(&self.data).map_err(io)?;
        let path = self.data.join(MODELS);
        let partial = path.with_extension("new");
        std::fs::write(&partial, text).map_err(io)?;
        std::fs::rename(&partial, &path).map_err(io)
    }

    /// « Enregistrer comme modèle »: the sandbox `sandbox` kept as the model `name`, its disk
    /// as it is now (paused while copied when it runs) and its settings; kept, not throwaway.
    pub fn save_model(&self, sandbox: &str, name: &str) -> Result<Model, Failure> {
        let found = self.get(sandbox)?;
        let name: String = name.trim().chars().take(MAX_MODEL_NAME).collect();
        if name.is_empty() {
            return Err(Failure::Invalid(crate::Invalid::Name));
        }
        let mut models = self.models();
        if models.len() >= MAX_MODELS {
            return Err(Failure::Refused(format!("{MAX_MODELS} models at most")));
        }
        let taken: Vec<String> = models.iter().map(|m| m.id.clone()).collect();
        let id = model_id(&name, &taken);
        let image = format!("{IMAGES}/{id}:1");
        let pause = match found.state {
            State::Running if self.limits => "--pause=true",
            _ => "--pause=false",
        };
        self.podman.run(
            &["commit", "-q", pause, &container(sandbox), &image],
            COMMIT,
        )?;
        let mut spec = found.spec.clone();
        spec.image = image;
        spec.base = None;
        spec.throwaway = false;
        spec.owner = Owner::Lab;
        let model = Model {
            id,
            name,
            spec,
            made: crate::engine::now(),
        };
        models.push(model.clone());
        if let Err(failure) = self.write_models(&models) {
            let _ = self.podman.run(&["rmi", &model.spec.image], QUICK);
            return Err(failure);
        }
        Ok(model)
    }

    /// The model `id` forgotten, and its image removed unless a sandbox still runs from it
    /// (then it goes with the last of them).
    pub fn remove_model(&self, id: &str) -> Result<(), Failure> {
        let mut models = self.models();
        let Some(at) = models.iter().position(|m| m.id == id) else {
            return Err(Failure::NotFound(id.to_owned()));
        };
        let model = models.remove(at);
        self.write_models(&models)?;
        if model.spec.image.starts_with(&format!("{IMAGES}/")) {
            let _ = self.podman.run(&["rmi", &model.spec.image], QUICK);
        }
        Ok(())
    }

    /// The spec of a new sandbox `name` from the model `id`.
    pub fn model_spec(&self, id: &str, name: &str) -> Result<Spec, Failure> {
        let model = self
            .models()
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| Failure::NotFound(id.to_owned()))?;
        let mut spec = model.spec;
        spec.name = name.to_owned();
        Ok(spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_s_id_is_its_name_made_a_host_name() {
        assert_eq!(model_id("Mon API Python", &[]), "mon-api-python");
        assert_eq!(model_id("Été 2026 !", &[]), "ete-2026");
        assert_eq!(model_id("2026", &[]), "modele-2026");
        assert_eq!(model_id("???", &[]), "modele");
        let taken = vec!["site".to_owned(), "site-2".to_owned()];
        assert_eq!(model_id("Site", &taken), "site-3");
        assert!(model_id(&"a".repeat(80), &[]).len() <= 24);
    }
}
