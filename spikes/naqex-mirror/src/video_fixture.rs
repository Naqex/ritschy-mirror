use super::*;

#[test]
#[ignore = "Offscreen D3D11 readback; run explicitly on the capture host"]
fn shoulder_preserves_midtones_and_separates_highlights() -> Result<(), String> {
    assert_eq!(size_of::<Params>(), 80);
    let factory: IDXGIFactory2 =
        unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.map_err(message)?;
    let adapter = unsafe { factory.EnumAdapters1(0) }.map_err(message)?;
    let (device, context) = device(&adapter)?;
    let levels = [0.0, 0.02, 0.18, 0.5, 0.75, 1.0, 2.0, 3.0, 4.0, 5.0];
    let mut pixels: Vec<[f32; 4]> = levels.iter().map(|v| [*v, *v, *v, 1.0]).collect();
    pixels.extend([
        [2.0, 0.1, 0.0, 1.0],
        [0.0, 2.0, 0.1, 1.0],
        [0.1, 0.0, 2.0, 1.0],
    ]);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: pixels.len() as u32,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr().cast(),
        SysMemPitch: (pixels.len() * 16) as u32,
        ..Default::default()
    };
    let (mut source, mut target, mut staging, mut view, mut rtv) = (None, None, None, None, None);
    let (mut vs, mut ps, mut buffer, mut sampler) = (None, None, None, None);
    unsafe {
        device
            .CreateTexture2D(&desc, Some(&data), Some(&mut source))
            .map_err(message)?;
        let source = source.as_ref().unwrap();
        device
            .CreateShaderResourceView(source, None, Some(&mut view))
            .map_err(message)?;
        device
            .CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..desc
                },
                None,
                Some(&mut target),
            )
            .map_err(message)?;
        device
            .CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..desc
                },
                None,
                Some(&mut staging),
            )
            .map_err(message)?;
        device
            .CreateRenderTargetView(target.as_ref().unwrap(), None, Some(&mut rtv))
            .map_err(message)?;
        device
            .CreateVertexShader(
                &compile(windows::core::s!("VSMain"), windows::core::s!("vs_5_0"))?,
                None,
                Some(&mut vs),
            )
            .map_err(message)?;
        device
            .CreatePixelShader(
                &compile(windows::core::s!("PSMain"), windows::core::s!("ps_5_0"))?,
                None,
                Some(&mut ps),
            )
            .map_err(message)?;
        device
            .CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Params>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut buffer),
            )
            .map_err(message)?;
        device
            .CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )
            .map_err(message)?;
        context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context.VSSetShader(vs.as_ref(), None);
        context.PSSetShader(ps.as_ref(), None);
        context.PSSetSamplers(0, Some(&[sampler]));
        context.PSSetShaderResources(0, Some(&[view]));
        context.PSSetConstantBuffers(0, Some(&[buffer.clone()]));
        context.OMSetRenderTargets(Some(&[rtv]), None);
        context.RSSetViewports(Some(&[D3D11_VIEWPORT {
            Width: pixels.len() as f32,
            Height: 1.0,
            MaxDepth: 1.0,
            ..Default::default()
        }]));
    }
    let render = |params: &Params| -> Result<Vec<[f32; 4]>, String> {
        unsafe {
            context.UpdateSubresource(
                buffer.as_ref().unwrap(),
                0,
                None,
                (params as *const Params).cast(),
                0,
                0,
            );
            context.Draw(3, 0);
            context.CopyResource(staging.as_ref().unwrap(), target.as_ref().unwrap());
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context
                .Map(
                    staging.as_ref().unwrap(),
                    0,
                    D3D11_MAP_READ,
                    0,
                    Some(&mut mapped),
                )
                .map_err(message)?;
            let result =
                std::slice::from_raw_parts(mapped.pData.cast::<[f32; 4]>(), pixels.len()).to_vec();
            context.Unmap(staging.as_ref().unwrap(), 0);
            Ok(result)
        }
    };
    let mut params = Params {
        scale: 1.0,
        peak: 5.0,
        linear: 1,
        tonemap: 1,
        exposure: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
        operator: 4,
        sharpness: 0.0,
        texel: [1.0 / pixels.len() as f32, 1.0],
        crop_min: [0.0, 0.0],
        crop_max: [1.0, 1.0],
        shoulder: shoulder(5.0),
    };
    let hdr = render(&params)?;
    assert!(hdr
        .iter()
        .flatten()
        .all(|v| v.is_finite() && (0.0..=1.0001).contains(v)));
    assert!(hdr[0][0].abs() < 0.0001);
    assert!(
        (hdr[2][0] - 0.46136).abs() < 0.002,
        "Mid-gray changed: {:?}",
        hdr[2]
    );
    assert!(
        (0.93..0.98).contains(&hdr[5][0]),
        "Diffuse white is gray or clipped: {:?}",
        hdr[5]
    );
    for pair in hdr[..10].windows(2) {
        assert!(
            pair[1][0] > pair[0][0],
            "Lost highlight/gray steps: {pair:?}"
        );
    }
    assert!((hdr[9][0] - 1.0).abs() < 0.0002);
    for pixel in &hdr[..10] {
        assert!((pixel[0] - pixel[1]).abs() < 0.0001 && (pixel[1] - pixel[2]).abs() < 0.0001);
    }
    params.operator = 0;
    let legacy = render(&params)?;
    assert!(legacy[5][0] < 0.8 && hdr[5][0] > legacy[5][0] + 0.15);
    params.tonemap = 0;
    params.scale = light(false, 200.0, 1000.0).0;
    let sdr = render(&params)?;
    assert!(
        (sdr[2][0] - 0.46136).abs() < 0.002 && (sdr[5][0] - 1.0).abs() < 0.0001,
        "SDR linear capture gained a second gamma pass"
    );
    println!("GPU readback: mid-gray {:.4}, HDR diffuse white {:.4} (legacy {:.4}), peak {:.4}, SDR white {:.4}; all gray steps distinct.", hdr[2][0], hdr[5][0], legacy[5][0], hdr[9][0], sdr[5][0]);
    Ok(())
}
