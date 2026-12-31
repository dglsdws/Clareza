use super::*;

#[test]
fn opengl_asks_for_what_the_3d_uses() {
    let gl = limits(wgpu::Backend::Gl);
    assert_eq!(gl.max_storage_buffers_per_shader_stage, STORAGE_BUFFERS);
    assert!(gl.max_storage_buffer_binding_size > 0);
    // No compute, which old OpenGL lacks and the program does not use.
    assert_eq!(gl.max_compute_workgroups_per_dimension, 0);
    assert!(!gl.check_limits(&wgpu::Limits::downlevel_webgl2_defaults()));
}

#[test]
fn hardware_comes_before_software() {
    use wgpu::DeviceType::*;
    let mut kinds = [Cpu, VirtualGpu, Other, IntegratedGpu, DiscreteGpu];
    kinds.sort_by_key(|k| order(*k, false));
    assert_eq!(kinds, [DiscreteGpu, IntegratedGpu, Other, VirtualGpu, Cpu]);
    kinds.sort_by_key(|k| order(*k, true));
    assert_eq!(kinds[..2], [IntegratedGpu, DiscreteGpu]);
}

#[test]
fn only_two_kinds_of_card_give_a_choice() {
    use wgpu::DeviceType::*;
    // The same card shows up once per graphics library.
    assert_eq!(
        Choice::new([IntegratedGpu, IntegratedGpu, Other, Cpu]),
        Choice::NoDedicated
    );
    assert_eq!(Choice::new([Cpu]), Choice::NoDedicated);
    assert_eq!(Choice::new([DiscreteGpu, Cpu]), Choice::OnlyDedicated);
    assert_eq!(Choice::new([IntegratedGpu, DiscreteGpu]), Choice::Both);
}

#[test]
fn without_adapters_explains() {
    assert_eq!(choose(&[], None, false).unwrap_err(), "no graphics adapter");
}
