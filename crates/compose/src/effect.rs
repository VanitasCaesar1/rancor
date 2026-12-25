//! Minimal effect graph nodes for `CompositionEffectFactory`: the compositor only needs to be
//! told which Direct2D effect it is and what its properties are.
use windows::core::*;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;

pub enum Value {
    F32(f32),
    U32(u32),
    Bool(bool),
    Many(Vec<f32>),
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct Effect {
    id: GUID,
    values: Vec<Value>,
    source: IGraphicsEffectSource,
}

impl Effect {
    /// More or less colour, and then `low + (high - low) * value`. In one step: on a large piece of glass every
    /// further one costs a good part of a frame.
    pub fn tone(source: IGraphicsEffectSource, colour: f32, low: f32, high: f32) -> IGraphicsEffect {
        /// D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT
        const STRAIGHT: u32 = 2;
        // How much of the brightness each colour makes up.
        const PART: [f32; 3] = [0.213, 0.715, 0.072];
        let k = high - low;
        let mut m = vec![];
        for (from, part) in PART.into_iter().enumerate() {
            m.extend((0..3).map(|to| k * (part * (1.0 - colour) + if from == to { colour } else { 0.0 })));
            m.push(0.0);
        }
        m.extend([0.0, 0.0, 0.0, 1.0, low, low, low, 0.0]);
        // What is behind is never transparent, so there is no need to take the opacity out and put it back.
        Effect { id: CLSID_D2D1ColorMatrix, values: vec![Value::Many(m), Value::U32(STRAIGHT), Value::Bool(true)], source }.into()
    }
    pub fn blur(source: IGraphicsEffectSource, sigma: f32) -> IGraphicsEffect {
        // Deviation, optimisation (balanced), border (hard: no transparent edge creeping in).
        Effect { id: CLSID_D2D1GaussianBlur, values: vec![Value::F32(sigma), Value::U32(1), Value::U32(1)], source }.into()
    }
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        match self.values.get(i as usize) {
            Some(Value::F32(v)) => PropertyValue::CreateSingle(*v)?.cast(),
            Some(Value::U32(v)) => PropertyValue::CreateUInt32(*v)?.cast(),
            Some(Value::Bool(v)) => PropertyValue::CreateBoolean(*v)?.cast(),
            Some(Value::Many(v)) => PropertyValue::CreateSingleArray(v)?.cast(),
            None => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        Ok(self.source.clone())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}
