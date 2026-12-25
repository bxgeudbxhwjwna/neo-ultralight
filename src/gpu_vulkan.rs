//! Device-local Vulkan UI images on a game's device and queue family.
//!
//! HTML/CSS remains CPU-rasterized. Its BGRA bytes are copied once into a
//! coherent upload buffer, then transferred on the GPU into a sampled image.
//! The game consumes the image directly; no readback or CPU frame wait occurs.

use ash::vk;
use ash::vk::Handle as _;
use core::ffi::c_void;
use std::collections::HashMap;

pub const BACKEND_VULKAN: u32 = 2;
const SLOTS: usize = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VulkanConfig {
    pub struct_size: u32,
    pub instance: usize,
    pub physical_device: usize,
    pub device: usize,
    pub queue: usize,
    pub queue_family_index: u32,
    pub get_instance_proc_addr: Option<vk::PFN_vkGetInstanceProcAddr>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeFrame {
    pub image: u64,
    pub image_view: u64,
    pub semaphore: u64,
    pub wait_value: u64,
    pub release_value: u64,
    pub serial: u64,
    pub format: u32,
    pub width: u32,
    pub height: u32,
}

pub struct VulkanBackend {
    device: ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    memory_properties: vk::PhysicalDeviceMemoryProperties,
    max_dimension: u32,
    views: HashMap<usize, VulkanView>,
    serial: u64,
}

struct VulkanView {
    output: vk::Image,
    output_memory: vk::DeviceMemory,
    view: vk::ImageView,
    semaphore: vk::Semaphore,
    slots: Vec<StagingSlot>,
    next_slot: usize,
    next_release: u64,
    pending_release: u64,
    serial: u64,
    width: u32,
    height: u32,
    broken: bool,
}

#[derive(Default)]
struct StagingSlot {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    mapped: usize,
    commands: vk::CommandBuffer,
    fence: vk::Fence,
}

impl StagingSlot {
    /// # Safety
    /// The device must be idle for this slot and handles must be unique/null.
    unsafe fn destroy(&mut self, device: &ash::Device, pool: vk::CommandPool) {
        // SAFETY: The caller guarantees idle, uniquely owned resources.
        unsafe {
            if self.fence != vk::Fence::null() {
                device.destroy_fence(self.fence, None);
            }
            if self.commands != vk::CommandBuffer::null() {
                device.free_command_buffers(pool, &[self.commands]);
            }
            if self.mapped != 0 {
                device.unmap_memory(self.memory);
            }
            if self.buffer != vk::Buffer::null() {
                device.destroy_buffer(self.buffer, None);
            }
            if self.memory != vk::DeviceMemory::null() {
                device.free_memory(self.memory, None);
            }
        }
        *self = Self::default();
    }
}

fn vk_error(operation: &str, error: vk::Result) -> String {
    format!("{operation} failed: {error}")
}

fn upload_layout(width: u32, height: u32, row_bytes: usize, len: usize) -> Result<usize, String> {
    if width == 0 || height == 0 {
        return Err("Vulkan texture dimensions must be nonzero".into());
    }
    let packed = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| "texture row size overflows usize".to_owned())?;
    if row_bytes < packed {
        return Err(format!("row_bytes must be at least {packed}"));
    }
    let required = row_bytes
        .checked_mul(height as usize - 1)
        .and_then(|prefix| prefix.checked_add(packed))
        .ok_or_else(|| "texture buffer size overflows usize".to_owned())?;
    if len < required {
        return Err(format!(
            "pixel buffer has {len} bytes; {required} are required"
        ));
    }
    packed
        .checked_mul(height as usize)
        .ok_or_else(|| "staging allocation size overflows usize".to_owned())
}

fn next_upload_values(next_release: u64, pending_release: u64) -> Result<(u64, u64, u64), String> {
    let signal = next_release;
    let next_release = signal
        .checked_add(1)
        .ok_or_else(|| "Vulkan timeline value exhausted".to_owned())?;
    // An upload cannot pass a still-pending consumer release on the timeline.
    if signal <= pending_release {
        return Err("Vulkan consumer lease ordering was violated".into());
    }
    Ok((pending_release, signal, next_release))
}

fn consumer_lease(next_release: u64) -> Result<(u64, u64), String> {
    let following = next_release
        .checked_add(1)
        .ok_or_else(|| "Vulkan consumer lease exhausted".to_owned())?;
    Ok((next_release, following))
}

fn function_pointer(function: vk::PFN_vkVoidFunction) -> *const c_void {
    // SAFETY: Vulkan represents optional functions and data pointers with the
    // same pointer width on supported ash targets; ash uses this conversion too.
    unsafe { std::mem::transmute(function) }
}

impl VulkanBackend {
    fn memory_type(&self, requirements: vk::MemoryRequirements, host: bool) -> Result<u32, String> {
        let required = if host {
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT
        } else {
            vk::MemoryPropertyFlags::DEVICE_LOCAL
        };
        self.memory_properties
            .memory_types_as_slice()
            .iter()
            .enumerate()
            .find(|(index, ty)| {
                requirements.memory_type_bits & (1 << index) != 0
                    && ty.property_flags.contains(required)
            })
            .map(|(index, _)| index as u32)
            .ok_or_else(|| format!("no suitable Vulkan memory type (host={host})"))
    }

    fn create_image(
        &self,
        width: u32,
        height: u32,
    ) -> Result<(vk::Image, vk::DeviceMemory), String> {
        if width > self.max_dimension || height > self.max_dimension {
            return Err(format!(
                "Vulkan image exceeds the device 2D limit ({})",
                self.max_dimension
            ));
        }
        // SAFETY: The borrowed device is live; the image has one mip/layer and
        // remains owned by the configured queue family throughout its lifetime.
        let image = unsafe {
            self.device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(vk::Format::B8G8R8A8_UNORM)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .initial_layout(vk::ImageLayout::UNDEFINED),
                None,
            )
        }
        .map_err(|error| vk_error("vkCreateImage", error))?;
        // SAFETY: `image` was just created on this same device.
        let requirements = unsafe { self.device.get_image_memory_requirements(image) };
        let memory = match self.allocate(requirements, false) {
            Ok(memory) => memory,
            Err(error) => {
                // SAFETY: No memory was bound and no other handle owns the image.
                unsafe { self.device.destroy_image(image, None) };
                return Err(error);
            }
        };
        // SAFETY: This dedicated allocation satisfies the image's requirements.
        if let Err(error) = unsafe { self.device.bind_image_memory(image, memory, 0) } {
            // SAFETY: Both resources are still owned by this failed operation.
            unsafe {
                self.device.destroy_image(image, None);
                self.device.free_memory(memory, None);
            }
            return Err(vk_error("vkBindImageMemory", error));
        }
        Ok((image, memory))
    }

    fn allocate(
        &self,
        requirements: vk::MemoryRequirements,
        host: bool,
    ) -> Result<vk::DeviceMemory, String> {
        let memory_type_index = self.memory_type(requirements, host)?;
        // SAFETY: The selected memory type is compatible and size is device-provided.
        unsafe {
            self.device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_type_index),
                None,
            )
        }
        .map_err(|error| vk_error("vkAllocateMemory", error))
    }

    fn create_staging(&self, bytes: usize) -> Result<StagingSlot, String> {
        let mut slot = StagingSlot::default();
        let result = (|| {
            // SAFETY: Buffer length is checked and usage is only a transfer source.
            slot.buffer = unsafe {
                self.device.create_buffer(
                    &vk::BufferCreateInfo::default()
                        .size(bytes as u64)
                        .usage(vk::BufferUsageFlags::TRANSFER_SRC)
                        .sharing_mode(vk::SharingMode::EXCLUSIVE),
                    None,
                )
            }
            .map_err(|error| vk_error("vkCreateBuffer", error))?;
            // SAFETY: The buffer was just created on this same device.
            let requirements = unsafe { self.device.get_buffer_memory_requirements(slot.buffer) };
            slot.memory = self.allocate(requirements, true)?;
            // SAFETY: This memory allocation meets the buffer requirements.
            unsafe { self.device.bind_buffer_memory(slot.buffer, slot.memory, 0) }
                .map_err(|error| vk_error("vkBindBufferMemory", error))?;
            // SAFETY: Coherent host memory remains mapped until slot destruction.
            let mapped = unsafe {
                self.device
                    .map_memory(slot.memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
            }
            .map_err(|error| vk_error("vkMapMemory", error))?;
            if mapped.is_null() {
                return Err("vkMapMemory returned null".to_owned());
            }
            slot.mapped = mapped as usize;
            // SAFETY: The command pool belongs to the queue family used to submit.
            slot.commands = unsafe {
                self.device.allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(self.command_pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
            }
            .map_err(|error| vk_error("vkAllocateCommandBuffers", error))?
            .remove(0);
            // SAFETY: Initially-signaled fences make never-submitted slots reusable.
            slot.fence = unsafe {
                self.device.create_fence(
                    &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )
            }
            .map_err(|error| vk_error("vkCreateFence", error))?;
            Ok(())
        })();
        if let Err(error) = result {
            // SAFETY: Nothing was submitted from this partially-created slot.
            unsafe { slot.destroy(&self.device, self.command_pool) };
            return Err(error);
        }
        Ok(slot)
    }

    fn create_view(&self, width: u32, height: u32, bytes: usize) -> Result<VulkanView, String> {
        let (output, output_memory) = self.create_image(width, height)?;
        let mut view = VulkanView {
            output,
            output_memory,
            view: vk::ImageView::null(),
            semaphore: vk::Semaphore::null(),
            slots: Vec::new(),
            next_slot: 0,
            next_release: 1,
            pending_release: 0,
            serial: 0,
            width,
            height,
            broken: false,
        };
        let result = (|| {
            // SAFETY: This view selects the complete, single-mip output image.
            view.view = unsafe {
                self.device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(output)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(vk::Format::B8G8R8A8_UNORM)
                        .subresource_range(color_range()),
                    None,
                )
            }
            .map_err(|error| vk_error("vkCreateImageView", error))?;
            let mut kind = vk::SemaphoreTypeCreateInfo::default()
                .semaphore_type(vk::SemaphoreType::TIMELINE)
                .initial_value(0);
            // SAFETY: Timeline support and enabled device feature were verified.
            view.semaphore = unsafe {
                self.device.create_semaphore(
                    &vk::SemaphoreCreateInfo::default().push_next(&mut kind),
                    None,
                )
            }
            .map_err(|error| vk_error("vkCreateSemaphore(timeline)", error))?;
            for _ in 0..SLOTS {
                view.slots.push(self.create_staging(bytes)?);
            }
            Ok(())
        })();
        if let Err(error) = result {
            // SAFETY: Creation failed before any submission, so all objects are idle.
            unsafe { view.destroy(&self.device, self.command_pool) };
            return Err(error);
        }
        Ok(view)
    }

    pub fn render(
        &mut self,
        key: usize,
        width: u32,
        height: u32,
        pixels: &[u8],
        row_bytes: usize,
    ) -> Result<(), String> {
        if key == 0 {
            return Err("view key must not be zero".into());
        }
        let bytes = upload_layout(width, height, row_bytes, pixels.len())?;
        if self.views.get(&key).is_some_and(|view| view.broken) {
            return Err("a Vulkan submission failed; recreate the native backend".into());
        }
        if self
            .views
            .get(&key)
            .is_none_or(|view| view.width != width || view.height != height)
        {
            self.destroy_view(key)?;
            let view = self.create_view(width, height, bytes)?;
            self.views.insert(key, view);
        }
        let serial = self
            .serial
            .checked_add(1)
            .ok_or_else(|| "Vulkan frame serial exhausted".to_owned())?;
        let view = self.views.get_mut(&key).expect("view was inserted");
        let slot = &mut view.slots[view.next_slot];
        // SAFETY: Fence polling never blocks the CPU and does not alter GPU state.
        match unsafe { self.device.get_fence_status(slot.fence) } {
            Ok(true) => {}
            Ok(false) => return Err("Vulkan staging slots are still in use; retry later".into()),
            Err(error) => return Err(vk_error("vkGetFenceStatus", error)),
        }
        let packed = width as usize * 4;
        // SAFETY: The slot is idle and mapped for the tightly packed allocation.
        // Each source row is valid under the separately validated input stride.
        unsafe {
            let output = slot.mapped as *mut u8;
            for row in 0..height as usize {
                std::ptr::copy_nonoverlapping(
                    pixels.as_ptr().add(row * row_bytes),
                    output.add(row * packed),
                    packed,
                );
            }
        }
        let to_transfer = vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(view.output)
            .subresource_range(color_range());
        let to_sample = vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(view.output)
            .subresource_range(color_range());
        let region = vk::BufferImageCopy::default()
            .buffer_row_length(width)
            .buffer_image_height(height)
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        // SAFETY: The slot is idle and command resources all belong to this device.
        let record = (|| unsafe {
            self.device.begin_command_buffer(
                slot.commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            self.device.cmd_pipeline_barrier(
                slot.commands,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_transfer],
            );
            self.device.cmd_copy_buffer_to_image(
                slot.commands,
                slot.buffer,
                view.output,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
            self.device.cmd_pipeline_barrier(
                slot.commands,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_sample],
            );
            self.device.end_command_buffer(slot.commands)
        })();
        if let Err(error) = record {
            view.broken = true;
            return Err(vk_error("recording Vulkan upload", error));
        }
        let (wait, signal, following) =
            next_upload_values(view.next_release, view.pending_release)?;
        let values = [wait, signal];
        let semaphores = [view.semaphore, view.semaphore];
        let wait_count = usize::from(wait != 0);
        // The timeline wait-value count must equal the actual semaphore count.
        let stages = [vk::PipelineStageFlags::ALL_COMMANDS];
        let commands = [slot.commands];
        let mut timeline = vk::TimelineSemaphoreSubmitInfo::default()
            .wait_semaphore_values(&values[..wait_count])
            .signal_semaphore_values(&values[1..]);
        let submit = vk::SubmitInfo::default()
            .wait_dst_stage_mask(&stages[..wait_count])
            .wait_semaphores(&semaphores[..wait_count])
            .command_buffers(&commands)
            .signal_semaphores(&semaphores[1..])
            .push_next(&mut timeline);
        // SAFETY: The slot fence was signaled and no submission currently uses it.
        if let Err(error) = unsafe { self.device.reset_fences(&[slot.fence]) } {
            view.broken = true;
            return Err(vk_error("vkResetFences", error));
        }
        // SAFETY: The command buffer and timeline semaphores are live and all
        // referenced host arrays outlive this synchronous queue submission.
        if let Err(error) = unsafe { self.device.queue_submit(self.queue, &[submit], slot.fence) } {
            view.broken = true;
            return Err(vk_error("vkQueueSubmit", error));
        }
        view.next_release = following;
        view.pending_release = signal;
        view.serial = serial;
        view.next_slot = (view.next_slot + 1) % SLOTS;
        self.serial = serial;
        Ok(())
    }

    pub fn frame(&mut self, key: usize) -> Result<NativeFrame, String> {
        let view = self
            .views
            .get_mut(&key)
            .ok_or_else(|| "no Vulkan frame for this View".to_owned())?;
        if view.serial == 0 {
            return Err("the View has not produced a Vulkan frame".into());
        }
        let (release, following) = consumer_lease(view.next_release)?;
        let wait = view.next_release - 1;
        view.next_release = following;
        view.pending_release = release;
        Ok(NativeFrame {
            image: view.output.as_raw(),
            image_view: view.view.as_raw(),
            semaphore: view.semaphore.as_raw(),
            wait_value: wait,
            release_value: release,
            serial: view.serial,
            format: vk::Format::B8G8R8A8_UNORM.as_raw() as u32,
            width: view.width,
            height: view.height,
        })
    }

    pub fn destroy_view(&mut self, key: usize) -> Result<(), String> {
        if !self.views.contains_key(&key) {
            return Ok(());
        }
        // The host must have submitted all consumption before this call. Keep
        // the resource record if waiting fails, so destruction can be retried.
        // SAFETY: Waiting once at teardown protects all command/staging resources.
        unsafe { self.device.device_wait_idle() }
            .map_err(|error| vk_error("vkDeviceWaitIdle during View destruction", error))?;
        let mut view = self.views.remove(&key).expect("view was checked");
        // SAFETY: The device is idle and the output is no longer externally used.
        unsafe { view.destroy(&self.device, self.command_pool) };
        Ok(())
    }
}

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    }
}

impl VulkanView {
    /// # Safety
    /// All use of these resources and the externally-borrowed output must have ended.
    unsafe fn destroy(&mut self, device: &ash::Device, pool: vk::CommandPool) {
        for slot in &mut self.slots {
            // SAFETY: The caller guarantees the device is idle and handles unique.
            unsafe { slot.destroy(device, pool) };
        }
        self.slots.clear();
        // SAFETY: The caller guarantees the device is idle and handles unique.
        unsafe {
            if self.semaphore != vk::Semaphore::null() {
                device.destroy_semaphore(self.semaphore, None);
            }
            if self.view != vk::ImageView::null() {
                device.destroy_image_view(self.view, None);
            }
            if self.output != vk::Image::null() {
                device.destroy_image(self.output, None);
            }
            if self.output_memory != vk::DeviceMemory::null() {
                device.free_memory(self.output_memory, None);
            }
        }
    }
}

impl Drop for VulkanBackend {
    fn drop(&mut self) {
        // SAFETY: The caller guarantees the host device outlives this backend.
        if unsafe { self.device.device_wait_idle() }.is_err() {
            // Without a successful wait, resource use cannot be proven complete.
            // The borrowed host device will reclaim its child objects at teardown.
            return;
        }
        for (_, mut view) in self.views.drain() {
            // SAFETY: Device idle makes all owned resources safe to release.
            unsafe { view.destroy(&self.device, self.command_pool) };
        }
        // SAFETY: Only the pool is owned; the host device and queue are borrowed.
        unsafe { self.device.destroy_command_pool(self.command_pool, None) };
    }
}

/// Create a backend on a game's live Vulkan 1.2 device and queue.
///
/// # Safety
/// All handles must belong to the same live instance/device, which must have
/// `timelineSemaphore` enabled. The queue family must support transfer commands.
/// The host externally synchronizes all queue submissions. The consuming queue
/// must use the same queue family (a different VkQueue is allowed). The host
/// waits `wait_value`, samples, then signals `release_value` in that same
/// consumption submission. All acquired consumption submissions must enter
/// their queue before a later upload is submitted. Submit all use before
/// View/backend teardown. `render` publishes content; `frame` reserves a
/// distinct consumer lease.
pub unsafe fn create(config: &VulkanConfig) -> Result<Box<VulkanBackend>, String> {
    if config.struct_size as usize != size_of::<VulkanConfig>() {
        return Err("VulkanConfig.struct_size does not match the ABI".into());
    }
    if config.instance == 0
        || config.physical_device == 0
        || config.device == 0
        || config.queue == 0
    {
        return Err("Vulkan instance, device, physical device and queue must be nonzero".into());
    }
    let loader = config
        .get_instance_proc_addr
        .ok_or_else(|| "get_instance_proc_addr must not be null".to_owned())?;
    // Vulkan dispatchable handles are pointers; ash stores their bits as usize.
    // Its non-dispatchable handles and VkPhysicalDevice use the 64-bit C ABI.
    let instance_handle = vk::Instance::from_raw(config.instance as u64);
    let physical_device = vk::PhysicalDevice::from_raw(config.physical_device as u64);
    let device_handle = vk::Device::from_raw(config.device as u64);
    let queue = vk::Queue::from_raw(config.queue as u64);
    // SAFETY: The callback has the native Vulkan signature and its loader
    // belongs to the supplied instance.
    let instance = unsafe {
        ash::Instance::load_with(
            |name| function_pointer(loader(instance_handle, name.as_ptr())),
            instance_handle,
        )
    };
    // SAFETY: The physical device belongs to the supplied instance.
    let properties = unsafe { instance.get_physical_device_properties(physical_device) };
    if properties.api_version < vk::API_VERSION_1_2 {
        return Err("Vulkan 1.2 is required for timeline semaphore frame handoff".into());
    }
    if properties.limits.max_image_dimension2_d == 0 {
        return Err("Vulkan reported an invalid maximum 2D image size".into());
    }
    let queue_families =
        unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
    let Some(family) = queue_families.get(config.queue_family_index as usize) else {
        return Err("Vulkan queue_family_index is out of range".into());
    };
    if !family
        .queue_flags
        .intersects(vk::QueueFlags::TRANSFER | vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE)
    {
        return Err("the Vulkan queue family does not support transfer commands".into());
    }
    let mut timeline_features = vk::PhysicalDeviceTimelineSemaphoreFeatures::default();
    let mut features = vk::PhysicalDeviceFeatures2::default().push_next(&mut timeline_features);
    // SAFETY: Both output structures are valid and correctly linked.
    unsafe { instance.get_physical_device_features2(physical_device, &mut features) };
    if timeline_features.timeline_semaphore == vk::FALSE {
        return Err("the Vulkan physical device does not support timeline semaphores".into());
    }
    // SAFETY: The physical device belongs to the supplied instance.
    let memory_properties =
        unsafe { instance.get_physical_device_memory_properties(physical_device) };
    // SAFETY: The physical device belongs to the supplied instance.
    let format = unsafe {
        instance.get_physical_device_format_properties(physical_device, vk::Format::B8G8R8A8_UNORM)
    };
    if !format
        .optimal_tiling_features
        .contains(vk::FormatFeatureFlags::TRANSFER_DST | vk::FormatFeatureFlags::SAMPLED_IMAGE)
    {
        return Err(
            "the Vulkan device cannot use B8G8R8A8_UNORM as a sampled transfer target".into(),
        );
    }
    // SAFETY: Device functions are resolved from this instance's real loader.
    let get_device = unsafe { loader(instance_handle, c"vkGetDeviceProcAddr".as_ptr()) }
        .ok_or_else(|| "vkGetDeviceProcAddr is unavailable".to_owned())?;
    // SAFETY: The signature matches the Vulkan ABI for this resolved function.
    let get_device: vk::PFN_vkGetDeviceProcAddr = unsafe { std::mem::transmute(get_device) };
    // SAFETY: The device belongs to the supplied instance and loader.
    let device = unsafe {
        ash::Device::load_with(
            |name| function_pointer(get_device(device_handle, name.as_ptr())),
            device_handle,
        )
    };
    // SAFETY: Name is NUL-terminated and the device remains live. An enabled
    // Vulkan 1.2 feature must expose its corresponding core device function.
    if unsafe { get_device(device_handle, c"vkGetSemaphoreCounterValue".as_ptr()) }.is_none() {
        return Err("enabled Vulkan 1.2 timeline functions are unavailable".into());
    }
    // SAFETY: The pool is owned by this backend and allocated on the supplied queue family.
    let command_pool = unsafe {
        device.create_command_pool(
            &vk::CommandPoolCreateInfo::default()
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
                .queue_family_index(config.queue_family_index),
            None,
        )
    }
    .map_err(|error| vk_error("vkCreateCommandPool", error))?;
    Ok(Box::new(VulkanBackend {
        device,
        queue,
        command_pool,
        memory_properties,
        max_dimension: properties.limits.max_image_dimension2_d,
        views: HashMap::new(),
        serial: 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_layout_validates_padding_and_overflow() {
        assert_eq!(upload_layout(3, 2, 16, 28).unwrap(), 24);
        assert!(upload_layout(3, 2, 16, 27).is_err());
        assert!(upload_layout(0, 2, 16, 28).is_err());
        assert!(upload_layout(3, 2, 11, 28).is_err());
        assert!(upload_layout(u32::MAX, 2, usize::MAX, 0).is_err());
    }

    #[test]
    fn timeline_leases_remain_ordered_across_static_frames() {
        let (wait, signal, next) = next_upload_values(1, 0).unwrap();
        assert_eq!((wait, signal, next), (0, 1, 2));
        let (release1, next) = consumer_lease(next).unwrap();
        let (release2, next) = consumer_lease(next).unwrap();
        assert_eq!((release1, release2, next), (2, 3, 4));
        let (wait, signal, next) = next_upload_values(next, release2).unwrap();
        assert_eq!((wait, signal, next), (3, 4, 5));
        // Reserve the next upload after its predecessor, then issue the
        // following consumer lease against the advanced timeline cursor.
        let (wait, signal, next) = next_upload_values(next, release2).unwrap();
        assert_eq!((wait, signal, next), (3, 5, 6));
        assert_eq!(consumer_lease(next).unwrap(), (6, 7));
        assert!(next_upload_values(4, 4).is_err());
        assert!(next_upload_values(u64::MAX, 0).is_err());
        assert!(consumer_lease(u64::MAX).is_err());
    }

    #[test]
    fn vulkan_format_abi_is_u32() {
        assert_eq!(vk::Format::B8G8R8A8_UNORM.as_raw(), 44);
        assert_eq!(size_of::<NativeFrame>(), 64);
    }
}
