//! One ONNX model. Sessions are loaded once and reused for every page.

use std::borrow::Cow;
use std::cell::RefCell;
use std::path::Path;

use ort::ep;
use ort::session::{Session, SessionInputValue, SessionOutputs};
use ort::value::Tensor;
use pagemelt_core::engine::EngineError;

/// The reference pipeline's default.
const THREADS: usize = 4;

pub(super) type Result<T> = std::result::Result<T, EngineError>;

pub(super) fn err(e: impl std::fmt::Display) -> EngineError {
    EngineError::Ocr(format!("Indra: {e}"))
}

/// A named input tensor.
pub(super) type Input = (Cow<'static, str>, SessionInputValue<'static>);

pub(super) fn input<T>(name: &'static str, shape: Vec<usize>, data: Vec<T>) -> Result<Input>
where
    T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static,
{
    let tensor = Tensor::from_array((shape, data)).map_err(err)?;
    Ok((Cow::Borrowed(name), SessionInputValue::from(tensor)))
}

/// The shape and floats of output `index`.
pub(super) fn floats<'a>(
    out: &'a SessionOutputs<'_>,
    index: usize,
) -> Result<(Vec<usize>, &'a [f32])> {
    if index >= out.len() {
        return Err(err("the model has fewer outputs than expected"));
    }
    let (shape, data) = out[index].try_extract_tensor::<f32>().map_err(err)?;
    Ok((
        shape
            .iter()
            .map(|&d| usize::try_from(d).unwrap_or(0))
            .collect(),
        data,
    ))
}

pub(super) fn ints<'a>(
    out: &'a SessionOutputs<'_>,
    index: usize,
) -> Result<(Vec<usize>, &'a [i64])> {
    if index >= out.len() {
        return Err(err("the model has fewer outputs than expected"));
    }
    let (shape, data) = out[index].try_extract_tensor::<i64>().map_err(err)?;
    Ok((
        shape
            .iter()
            .map(|&d| usize::try_from(d).unwrap_or(0))
            .collect(),
        data,
    ))
}

#[derive(Debug)]
pub(super) struct Model(RefCell<Session>);

impl Model {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(err(format!("model file missing: {}", path.display())));
        }
        // The environment is process-wide and shared with PP-OCR.
        let environment = oar_ocr::core::inference::initialize_ort_environment().map_err(err)?;
        let session = Session::builder(&environment)
            .map_err(err)?
            .with_intra_threads(THREADS)
            .map_err(err)?
            .with_inter_threads(1)
            .map_err(err)?
            // The CPU arena keeps every batch shape it has seen: gigabytes on long scans.
            .with_execution_providers([ep::CPU::default().with_arena_allocator(false).build()])
            .map_err(err)?
            .commit_from_file(path)
            .map_err(err)?;
        Ok(Self(RefCell::new(session)))
    }

    pub fn run<R>(
        &self,
        inputs: Vec<Input>,
        read: impl FnOnce(&SessionOutputs<'_>) -> Result<R>,
    ) -> Result<R> {
        let mut session = self.0.try_borrow_mut().map_err(err)?;
        let outputs = session.run(inputs).map_err(err)?;
        read(&outputs)
    }

    /// The fixed dimensions of the named input; -1 where the model leaves one free.
    pub fn input_shape(&self, name: &str) -> Option<Vec<i64>> {
        let session = self.0.try_borrow().ok()?;
        let outlet = session.inputs().iter().find(|o| o.name() == name)?;
        Some(outlet.dtype().tensor_shape()?.to_vec())
    }

    pub fn metadata(&self, key: &str) -> Option<String> {
        let session = self.0.try_borrow().ok()?;
        session.metadata().ok()?.custom(key)
    }
}
