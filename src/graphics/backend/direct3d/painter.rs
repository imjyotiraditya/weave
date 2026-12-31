//! Drawing with Direct3D 11.
//!
//! Nothing else uses the context, so state that never changes is set once.

use std::collections::HashMap;
use std::mem::offset_of;

use bytemuck::Pod;
use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R16_UINT,
    DXGI_FORMAT_R16G16_SINT, DXGI_FORMAT_R32G32_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::core::{Interface, PCSTR, Result, s};

use crate::color::Premultiplied;
use crate::geometry::Rect;
use crate::graphics::batch::{Batches, Command, pixels};
use crate::graphics::mesh::{ATLAS, ATLAS_STEPS, FAR_SIDE, Pixels, TextureId, Upload, Vertex};

const SHADERS: &str = include_str!("shaders.hlsl");

/// Name, format and offset of each vertex attribute.
const ATTRIBUTES: [(PCSTR, DXGI_FORMAT, usize); 3] = [
    (
        s!("POSITION"),
        DXGI_FORMAT_R32G32_FLOAT,
        offset_of!(Vertex, pos),
    ),
    (
        s!("TEXCOORD"),
        DXGI_FORMAT_R16G16_SINT,
        offset_of!(Vertex, uv),
    ),
    (
        s!("COLOR"),
        DXGI_FORMAT_R8G8B8A8_UNORM,
        offset_of!(Vertex, color),
    ),
];

struct Texture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    /// The `Source` of the shaders.
    constants: ID3D11Buffer,
}

/// A buffer that is written anew in every frame.
struct Stream {
    kind: D3D11_BIND_FLAG,
    buffer: Option<ID3D11Buffer>,
    /// In bytes.
    room: usize,
}

pub struct Painter {
    device: ID3D11Device,
    context: ID3D11DeviceContext1,
    vertices: Stream,
    indices: Stream,
    textures: HashMap<TextureId, Texture>,
    size: [u32; 2],
    pixels_per_point: f32,
}

impl Painter {
    pub fn new() -> Result<Self> {
        let (device, context) = open_device()?;
        set_state(&device, &context)?;
        Ok(Self {
            device,
            context,
            vertices: Stream::new(D3D11_BIND_VERTEX_BUFFER),
            indices: Stream::new(D3D11_BIND_INDEX_BUFFER),
            textures: HashMap::new(),
            size: [1; 2],
            pixels_per_point: 1.0,
        })
    }

    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    /// The longest side a texture may have.
    pub fn max_texture_side(&self) -> u32 {
        // SAFETY: a query on a live device.
        match unsafe { self.device.GetFeatureLevel() } {
            D3D_FEATURE_LEVEL_11_0 => 16_384,
            _ => 8192,
        }
    }

    /// Lets go of the target, which holds on to the window's buffers.
    pub fn release_target(&self) {
        // SAFETY: a plain call on a live context.
        unsafe { self.context.OMSetRenderTargets(None, None) };
    }

    /// Sets the size to draw at, in physical pixels.
    pub fn resize(&mut self, size: [u32; 2], pixels_per_point: f32) -> Result<()> {
        self.size = size;
        self.pixels_per_point = pixels_per_point;
        let [width, height] = size.map(|side| side as f32);
        let scale = [2.0, -2.0].map(|units| units * pixels_per_point);
        let constants = [scale[0] / width, scale[1] / height, 0.0, 0.0];
        let constants = create_constants(&self.device, &constants)?;
        let viewport = D3D11_VIEWPORT {
            Width: width,
            Height: height,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // SAFETY: plain calls on a live context, which keeps the buffer alive.
        unsafe {
            self.context
                .VSSetConstantBuffers(0, Some(&[Some(constants)]));
            self.context.RSSetViewports(Some(&[viewport]));
        }
        Ok(())
    }

    /// Creates a texture, or replaces part of one.
    pub fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<()> {
        let [width, height] = upload.size;
        let (format, bytes): (_, &[u8]) = match &upload.pixels {
            Pixels::Mask(mask) => (DXGI_FORMAT_R8_UNORM, mask),
            Pixels::Color(color) => (DXGI_FORMAT_R8G8B8A8_UNORM, bytemuck::cast_slice(color)),
        };
        let row = bytes.len() as u32 / height.max(1);
        if let Some([x, y]) = upload.at
            && let Some(texture) = self.textures.get(&id)
        {
            let area = D3D11_BOX {
                left: x,
                top: y,
                front: 0,
                right: x + width,
                bottom: y + height,
                back: 1,
            };
            let (texture, bytes) = (&texture.texture, bytes.as_ptr().cast());
            // SAFETY: `bytes` holds `height` rows of `row` bytes, in the format
            // the texture was made with.
            unsafe {
                self.context
                    .UpdateSubresource(texture, 0, Some(&area), bytes, row, 0);
            }
            return Ok(());
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let content = D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr().cast(),
            SysMemPitch: row,
            SysMemSlicePitch: 0,
        };
        // SAFETY: as above.
        let texture = created(|texture| unsafe {
            self.device
                .CreateTexture2D(&description, Some(&content), Some(texture))
        })?;
        // SAFETY: the texture was created by this device to be read in shaders.
        let view = created(|view| unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(view))
        })?;
        let [x, y] = if id == ATLAS {
            upload
                .size
                .map(|side| 1.0 / (side as f32 * f32::from(ATLAS_STEPS)))
        } else {
            [1.0 / f32::from(FAR_SIDE); 2]
        };
        let is_mask = u32::from(format == DXGI_FORMAT_R8_UNORM);
        let constants = [x.to_bits(), y.to_bits(), is_mask, 0];
        let texture = Texture {
            texture,
            view,
            constants: create_constants(&self.device, &constants)?,
        };
        self.textures.insert(id, texture);
        Ok(())
    }

    pub fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    pub fn draw(
        &mut self,
        target: &ID3D11RenderTargetView,
        batches: &Batches,
        background: Premultiplied,
    ) -> Result<()> {
        let (device, context) = (&self.device, &self.context);
        let vertices = self.vertices.write(device, context, &batches.vertices)?;
        let indices = self.indices.write(device, context, &batches.indices)?;
        let background = background.0.map(|v| f32::from(v) / 255.0);
        let (stride, start) = (size_of::<Vertex>() as u32, 0);
        let mut texture = None;
        // SAFETY: everything bound belongs to this device, every index is below
        // the number of vertices written, and the input layout is `Vertex`'s.
        unsafe {
            // Showing a frame takes the target away.
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.IASetVertexBuffers(0, 1, Some(&vertices), Some(&stride), Some(&start));
            context.IASetIndexBuffer(indices.as_ref(), DXGI_FORMAT_R16_UINT, 0);
            for command in &batches.commands {
                let draw = match command {
                    Command::Clear { area, covered } => {
                        self.clear(target, *area, *covered, background);
                        continue;
                    }
                    Command::Draw(draw) => draw,
                    // Recorded as triangles for this backend.
                    Command::Box(..) | Command::Text { .. } => continue,
                };
                let Some(source) = self.textures.get(&draw.texture) else {
                    continue;
                };
                if texture.replace(draw.texture) != Some(draw.texture) {
                    let constants = [Some(source.constants.clone())];
                    context.VSSetConstantBuffers(1, Some(&constants));
                    context.PSSetConstantBuffers(1, Some(&constants));
                    context.PSSetShaderResources(0, Some(&[Some(source.view.clone())]));
                }
                context.RSSetScissorRects(Some(&[self.pixels(draw.clip)]));
                context.DrawIndexed(
                    draw.indices.len() as u32,
                    draw.indices.start as u32,
                    draw.base as i32,
                );
            }
        }
        Ok(())
    }

    /// Clearing the whole window lets the GPU forget the old content, so that is
    /// done even if it is covered.
    fn clear(&self, target: &ID3D11RenderTargetView, area: Rect, covered: bool, color: [f32; 4]) {
        let [right, bottom] = self.size.map(|side| side as i32);
        let whole = RECT {
            left: 0,
            top: 0,
            right,
            bottom,
        };
        let area = self.pixels(area);
        // SAFETY: plain calls on a live context, with a target of its device.
        unsafe {
            if area == whole {
                self.context.ClearRenderTargetView(target, &color);
            } else if !covered {
                self.context.ClearView(target, &color, Some(&[area]));
            }
        }
    }

    fn pixels(&self, area: Rect) -> RECT {
        let [left, top, right, bottom] = pixels(area, self.pixels_per_point, self.size);
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The pixels of `source`, which has the size of the window, as RGBA rows,
    /// top row first.
    pub fn read_pixels(&self, source: &ID3D11Texture2D) -> Result<Vec<u8>> {
        let [width, height] = self.size.map(|side| side as usize);
        let mut description = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `copy` has the size and format of `source`. While it is mapped,
        // each of its rows holds four bytes per pixel, `RowPitch` bytes apart.
        unsafe {
            source.GetDesc(&mut description);
            description.Usage = D3D11_USAGE_STAGING;
            description.BindFlags = 0;
            description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            description.MiscFlags = 0;
            let copy: ID3D11Texture2D =
                created(|copy| self.device.CreateTexture2D(&description, None, Some(copy)))?;
            self.context.CopyResource(&copy, source);
            let mut rows = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut rows))?;
            let mut data = Vec::with_capacity(width * height * 4);
            for y in 0..height {
                let row = rows.pData.cast::<u8>().add(y * rows.RowPitch as usize);
                data.extend_from_slice(std::slice::from_raw_parts(row, width * 4));
            }
            self.context.Unmap(&copy, 0);
            Ok(data)
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // Until then the window's buffers live on, and it cannot have new ones.
        // SAFETY: plain calls on a live context.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }
}

impl Stream {
    fn new(kind: D3D11_BIND_FLAG) -> Self {
        Self {
            kind,
            buffer: None,
            room: 0,
        }
    }

    /// Replaces the content, and returns the buffer that holds it.
    fn write<T: Pod>(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext1,
        content: &[T],
    ) -> Result<Option<ID3D11Buffer>> {
        let bytes: &[u8] = bytemuck::cast_slice(content);
        if bytes.len() > self.room {
            let room = bytes.len().next_power_of_two();
            let description = D3D11_BUFFER_DESC {
                ByteWidth: room as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: self.kind.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            // SAFETY: a plain call on a live device.
            let buffer =
                created(|buffer| unsafe { device.CreateBuffer(&description, None, Some(buffer)) })?;
            self.buffer = Some(buffer);
            self.room = room;
        }
        if let Some(buffer) = &self.buffer
            && !bytes.is_empty()
        {
            let mut memory = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: while it is mapped, the buffer has room for `bytes`.
            unsafe {
                context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut memory))?;
                bytes
                    .as_ptr()
                    .copy_to_nonoverlapping(memory.pData.cast(), bytes.len());
                context.Unmap(buffer, 0);
            }
        }
        Ok(self.buffer.clone())
    }
}

/// What `create` leaves in the place it is given. Every method of the device
/// that creates something fills it, or returns an error.
fn created<T>(create: impl FnOnce(*mut Option<T>) -> Result<()>) -> Result<T> {
    let mut made = None;
    create(&mut made)?;
    made.ok_or_else(windows::core::Error::empty)
}

fn open_device() -> Result<(ID3D11Device, ID3D11DeviceContext1)> {
    let levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut context = None;
    // SAFETY: a plain call; both places outlive it.
    let device = created(|device| unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_SINGLETHREADED,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(device),
            None,
            Some(&mut context),
        )
    })?;
    let context: ID3D11DeviceContext = context.ok_or_else(windows::core::Error::empty)?;
    Ok((device, context.cast()?))
}

/// Sets everything that is the same for all frames.
fn set_state(device: &ID3D11Device, context: &ID3D11DeviceContext1) -> Result<()> {
    let place = compile(s!("place"), s!("vs_4_0"))?;
    let fill = compile(s!("fill"), s!("ps_4_0"))?;
    let layout = ATTRIBUTES.map(|(name, format, offset)| D3D11_INPUT_ELEMENT_DESC {
        SemanticName: name,
        Format: format,
        AlignedByteOffset: offset as u32,
        ..Default::default()
    });
    // Colours are multiplied by their alpha beforehand.
    let over = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        SrcBlend: D3D11_BLEND_ONE,
        DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: D3D11_BLEND_ONE,
        DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    let blend = D3D11_BLEND_DESC {
        RenderTarget: [over; 8],
        ..Default::default()
    };
    let clipped = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        ScissorEnable: true.into(),
        DepthClipEnable: true.into(),
        ..Default::default()
    };
    let stretched = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        ..Default::default()
    };
    // SAFETY: the shaders were compiled for the stage they are used in, and the
    // descriptions outlive the calls. The context keeps what is bound alive.
    unsafe {
        let layout = created(|made| device.CreateInputLayout(&layout, &place, Some(made)))?;
        let place = created(|made| device.CreateVertexShader(&place, None, Some(made)))?;
        let fill = created(|made| device.CreatePixelShader(&fill, None, Some(made)))?;
        let blend = created(|made| device.CreateBlendState(&blend, Some(made)))?;
        let clipped = created(|made| device.CreateRasterizerState(&clipped, Some(made)))?;
        let stretched = created(|made| device.CreateSamplerState(&stretched, Some(made)))?;
        context.IASetInputLayout(&layout);
        context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context.VSSetShader(&place, None);
        context.PSSetShader(&fill, None);
        context.PSSetSamplers(0, Some(&[Some(stretched)]));
        context.RSSetState(&clipped);
        context.OMSetBlendState(&blend, None, u32::MAX);
    }
    Ok(())
}

/// Compiles the function of this name in `SHADERS`.
fn compile(function: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source is as long as stated, and a blob owns its bytes for as
    // long as it lives.
    unsafe {
        D3DCompile(
            SHADERS.as_ptr().cast(),
            SHADERS.len(),
            None,
            None,
            None,
            function,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            None,
        )?;
        let code = code.ok_or_else(windows::core::Error::empty)?;
        let bytes = code.GetBufferPointer().cast::<u8>();
        Ok(std::slice::from_raw_parts(bytes, code.GetBufferSize()).to_vec())
    }
}

/// A buffer of constants for the shaders that never changes.
fn create_constants<T: Pod>(device: &ID3D11Device, constants: &[T; 4]) -> Result<ID3D11Buffer> {
    let description = D3D11_BUFFER_DESC {
        ByteWidth: size_of_val(constants) as u32,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let content = D3D11_SUBRESOURCE_DATA {
        pSysMem: constants.as_ptr().cast(),
        ..Default::default()
    };
    // SAFETY: `content` points to as many bytes as the buffer has.
    created(|buffer| unsafe { device.CreateBuffer(&description, Some(&content), Some(buffer)) })
}
