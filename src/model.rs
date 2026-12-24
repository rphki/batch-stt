//! Whisper encoder/decoder, ported from mlx-whisper `whisper.py` (float16 only).

use std::{collections::HashMap, path::Path};

use anyhow::{Context, Result, ensure};
use mlx_rs::{Array, Dtype, fast, nn, ops, ops::indexing::IndexOp, transforms};

const DTYPE: Dtype = Dtype::Float16;

pub struct Dims {
    pub n_mels: usize,
    pub n_audio_ctx: usize,
    pub n_audio_state: usize,
    pub n_audio_head: usize,
    pub n_audio_layer: usize,
    pub n_vocab: usize,
    pub n_text_ctx: usize,
    pub n_text_head: usize,
    pub n_text_layer: usize,
}

type Weights = HashMap<String, Array>;

fn take(w: &mut Weights, key: &str) -> Result<Array> {
    w.remove(key).with_context(|| format!("missing weight {key}"))
}

/// Scalars must be float16: a float32 scalar array would promote the whole graph.
fn scalar(v: f32) -> Result<Array> {
    Ok(Array::from_f32(v).as_dtype(DTYPE)?)
}

struct Linear {
    weight_t: Array,
    bias: Option<Array>,
}

impl Linear {
    fn load(w: &mut Weights, prefix: &str) -> Result<Self> {
        Ok(Self {
            weight_t: take(w, &format!("{prefix}.weight"))?.t(),
            bias: w.remove(&format!("{prefix}.bias")),
        })
    }

    fn forward(&self, x: &Array) -> Result<Array> {
        Ok(match &self.bias {
            Some(b) => ops::addmm(b, x, &self.weight_t, None, None)?,
            None => x.matmul(&self.weight_t)?,
        })
    }
}

struct LayerNorm {
    weight: Array,
    bias: Array,
}

impl LayerNorm {
    fn load(w: &mut Weights, prefix: &str) -> Result<Self> {
        Ok(Self {
            weight: take(w, &format!("{prefix}.weight"))?,
            bias: take(w, &format!("{prefix}.bias"))?,
        })
    }

    fn forward(&self, x: &Array) -> Result<Array> {
        Ok(fast::layer_norm(x, &self.weight, &self.bias, 1e-5)?)
    }
}

type Kv = (Array, Array);

struct Attention {
    n_head: i32,
    scale: Array,
    query: Linear,
    key: Linear,
    value: Linear,
    out: Linear,
}

impl Attention {
    fn load(w: &mut Weights, prefix: &str, n_state: usize, n_head: usize) -> Result<Self> {
        Ok(Self {
            n_head: n_head as i32,
            scale: scalar(((n_state / n_head) as f32).powf(-0.25))?,
            query: Linear::load(w, &format!("{prefix}.query"))?,
            key: Linear::load(w, &format!("{prefix}.key"))?,
            value: Linear::load(w, &format!("{prefix}.value"))?,
            out: Linear::load(w, &format!("{prefix}.out"))?,
        })
    }

    fn attend(&self, x: &Array, (k, v): &Kv, mask: Option<&Array>) -> Result<Array> {
        let q = self.query.forward(x)?;
        let (b, n, state) = (q.dim(0), q.dim(1), q.dim(2));
        let h = self.n_head;
        let split = |a: &Array, axes: &[i32]| -> Result<Array> {
            Ok(a.reshape(&[b, a.dim(1), h, -1])?.transpose_axes(axes)?)
        };
        let q = split(&q, &[0, 2, 1, 3])?.multiply(&self.scale)?;
        let k = split(k, &[0, 2, 3, 1])?.multiply(&self.scale)?;
        let v = split(v, &[0, 2, 1, 3])?;
        let mut qk = q.matmul(&k)?;
        if let Some(mask) = mask {
            qk = qk.add(mask)?;
        }
        let w = ops::softmax_axis(&qk, -1, true)?;
        let y = w.matmul(&v)?.transpose_axes(&[0, 2, 1, 3])?.reshape(&[b, n, state])?;
        self.out.forward(&y)
    }

    fn kv(&self, x: &Array) -> Result<Kv> {
        Ok((self.key.forward(x)?, self.value.forward(x)?))
    }
}

struct Block {
    attn: Attention,
    attn_ln: LayerNorm,
    cross: Option<(Attention, LayerNorm)>,
    mlp1: Linear,
    mlp2: Linear,
    mlp_ln: LayerNorm,
}

#[derive(Default)]
struct BlockCache {
    own: Option<Kv>,
    cross: Option<Kv>,
}

impl Block {
    fn load(w: &mut Weights, p: &str, state: usize, head: usize, cross: bool) -> Result<Self> {
        Ok(Self {
            attn: Attention::load(w, &format!("{p}.attn"), state, head)?,
            attn_ln: LayerNorm::load(w, &format!("{p}.attn_ln"))?,
            cross: if cross {
                Some((
                    Attention::load(w, &format!("{p}.cross_attn"), state, head)?,
                    LayerNorm::load(w, &format!("{p}.cross_attn_ln"))?,
                ))
            } else {
                None
            },
            mlp1: Linear::load(w, &format!("{p}.mlp1"))?,
            mlp2: Linear::load(w, &format!("{p}.mlp2"))?,
            mlp_ln: LayerNorm::load(w, &format!("{p}.mlp_ln"))?,
        })
    }

    fn forward(
        &self,
        x: &Array,
        audio: Option<&Array>,
        mask: Option<&Array>,
        cache: &mut BlockCache,
    ) -> Result<Array> {
        let y = self.attn_ln.forward(x)?;
        let (mut k, mut v) = self.attn.kv(&y)?;
        if let Some((pk, pv)) = &cache.own {
            k = ops::concatenate(&[pk, &k], 1)?;
            v = ops::concatenate(&[pv, &v], 1)?;
        }
        let kv = (k, v);
        let mut x = x.add(self.attn.attend(&y, &kv, mask)?)?;
        if let (Some((cross, ln)), Some(audio)) = (&self.cross, audio) {
            cache.own = Some(kv);
            if cache.cross.is_none() {
                cache.cross = Some(cross.kv(audio)?);
            }
            let kv = cache.cross.as_ref().expect("just set");
            x = x.add(cross.attend(&ln.forward(&x)?, kv, None)?)?;
        }
        let y = nn::gelu(self.mlp1.forward(&self.mlp_ln.forward(&x)?)?)?;
        Ok(x.add(self.mlp2.forward(&y)?)?)
    }
}

struct Conv {
    weight: Array,
    bias: Array,
    stride: i32,
}

impl Conv {
    fn load(w: &mut Weights, prefix: &str, stride: i32) -> Result<Self> {
        Ok(Self {
            weight: take(w, &format!("{prefix}.weight"))?,
            bias: take(w, &format!("{prefix}.bias"))?,
            stride,
        })
    }

    fn forward(&self, x: &Array) -> Result<Array> {
        let y = ops::conv1d(x, &self.weight, self.stride, 1, None, None)?;
        Ok(y.add(&self.bias)?)
    }
}

/// Decoder key/value cache for one 30-second window.
#[derive(Default)]
pub struct Cache {
    offset: i32,
    blocks: Vec<BlockCache>,
}

pub struct Whisper {
    pub dims: Dims,
    conv1: Conv,
    conv2: Conv,
    audio_pos: Array,
    encoder: Vec<Block>,
    ln_post: LayerNorm,
    embedding: Array,
    embedding_t: Array,
    text_pos: Array,
    decoder: Vec<Block>,
    ln: LayerNorm,
    causal_mask: Array,
}

fn sinusoids(length: usize, channels: usize) -> Result<Array> {
    let half = channels / 2;
    let inc = 10_000f64.ln() / (half - 1) as f64;
    let inv = Array::from_f32(-inc as f32)
        .multiply(ops::arange::<_, f32>(0.0, half as f32, None)?)?
        .exp()?;
    let t = ops::arange::<_, f32>(0.0, length as f32, None)?.reshape(&[-1, 1])?;
    let t = t.multiply(inv.reshape(&[1, -1])?)?;
    Ok(ops::concatenate(&[t.sin()?, t.cos()?], 1)?)
}

impl Whisper {
    /// Loads an mlx-community Whisper folder (`config.json` plus weights).
    pub fn load(dir: &Path) -> Result<Self> {
        let config = std::fs::read_to_string(dir.join("config.json"))
            .with_context(|| format!("no config.json in {}", dir.display()))?;
        let config: serde_json::Value = serde_json::from_str(&config)?;
        ensure!(config.get("quantization").is_none(), "quantized models are not supported yet");
        let n = |key: &str| -> Result<usize> {
            Ok(config[key].as_u64().with_context(|| format!("no {key} in config.json"))? as usize)
        };
        let dims = Dims {
            n_mels: n("n_mels")?,
            n_audio_ctx: n("n_audio_ctx")?,
            n_audio_state: n("n_audio_state")?,
            n_audio_head: n("n_audio_head")?,
            n_audio_layer: n("n_audio_layer")?,
            n_vocab: n("n_vocab")?,
            n_text_ctx: n("n_text_ctx")?,
            n_text_head: n("n_text_head")?,
            n_text_layer: n("n_text_layer")?,
        };
        ensure!(dims.n_vocab >= 51865, "English-only models are not supported yet");
        let text_state = n("n_text_state")?;

        let safetensors = dir.join("weights.safetensors");
        let mut weights = if safetensors.exists() {
            Array::load_safetensors(&safetensors)?
        } else {
            crate::npz::load(&dir.join("weights.npz"))?
        };
        for array in weights.values_mut() {
            if array.dtype() == Dtype::Float32 {
                *array = array.as_dtype(DTYPE)?;
            }
        }
        transforms::eval(weights.values())?;

        let w = &mut weights;
        let ctx = dims.n_text_ctx;
        let mask: Vec<f32> = (0..ctx * ctx)
            .map(|i| if i % ctx > i / ctx { f32::NEG_INFINITY } else { 0.0 })
            .collect();
        let embedding = take(w, "decoder.token_embedding.weight")?;
        let model = Self {
            conv1: Conv::load(w, "encoder.conv1", 1)?,
            conv2: Conv::load(w, "encoder.conv2", 2)?,
            audio_pos: sinusoids(dims.n_audio_ctx, dims.n_audio_state)?.as_dtype(DTYPE)?,
            encoder: (0..dims.n_audio_layer)
                .map(|i| {
                    let p = format!("encoder.blocks.{i}");
                    Block::load(w, &p, dims.n_audio_state, dims.n_audio_head, false)
                })
                .collect::<Result<_>>()?,
            ln_post: LayerNorm::load(w, "encoder.ln_post")?,
            embedding_t: embedding.t(),
            embedding,
            text_pos: take(w, "decoder.positional_embedding")?,
            decoder: (0..dims.n_text_layer)
                .map(|i| {
                    let p = format!("decoder.blocks.{i}");
                    Block::load(w, &p, text_state, dims.n_text_head, true)
                })
                .collect::<Result<_>>()?,
            ln: LayerNorm::load(w, "decoder.ln")?,
            causal_mask: Array::from_slice(&mask, &[ctx as i32, ctx as i32]).as_dtype(DTYPE)?,
            dims,
        };
        transforms::eval([&model.audio_pos, &model.causal_mask])?;
        Ok(model)
    }

    pub fn num_languages(&self) -> usize {
        self.dims.n_vocab - 51765 - 1
    }

    /// `mel`: `[1, 3000, n_mels]`, returns `[1, n_audio_ctx, n_audio_state]`.
    pub fn encode(&self, mel: &Array) -> Result<Array> {
        let x = nn::gelu(self.conv1.forward(&mel.as_dtype(DTYPE)?)?)?;
        let x = nn::gelu(self.conv2.forward(&x)?)?;
        let mut x = x.add(&self.audio_pos)?;
        for block in &self.encoder {
            x = block.forward(&x, None, None, &mut BlockCache::default())?;
        }
        let x = self.ln_post.forward(&x)?;
        ensure!(x.dtype() == DTYPE, "encoder was promoted to {:?}", x.dtype());
        Ok(x)
    }

    /// `tokens`: `[1, n]`, returns float32 logits `[1, n, n_vocab]`.
    pub fn decode(&self, tokens: &Array, audio: &Array, cache: &mut Cache) -> Result<Array> {
        cache.blocks.resize_with(self.decoder.len(), BlockCache::default);
        let n = tokens.dim(1);
        let pos = self.text_pos.index(cache.offset..cache.offset + n);
        let mut x = self.embedding.take_axis(tokens, 0)?.add(pos)?;
        // A single cached step only sees the past, so its mask would be all zeros.
        let mask = (n > 1).then(|| self.causal_mask.index((..n, ..n)));
        for (block, c) in self.decoder.iter().zip(&mut cache.blocks) {
            x = block.forward(&x, Some(audio), mask.as_ref(), c)?;
        }
        cache.offset += n;
        let logits = self.ln.forward(&x)?.matmul(&self.embedding_t)?;
        ensure!(logits.dtype() == DTYPE, "decoder was promoted to {:?}", logits.dtype());
        Ok(logits.as_dtype(Dtype::Float32)?)
    }
}
