//! Compile-time checks for the C ABI consumed by the upstream JNI adapter.
//!
//! These checks complement the C layout smoke tests: assigning each export to
//! a function pointer checks its name, ABI, argument types, and return type.

use core::ffi::{c_char, c_int, c_uint, c_void};
use std::mem::{align_of, offset_of, size_of};

#[cfg(feature = "javascript")]
use neo_ultralight::javascript::*;
#[cfg(feature = "javascript")]
use neo_ultralight::javascript_class::*;
#[cfg(feature = "javascript")]
use neo_ultralight::javascript_java::*;
#[cfg(feature = "javascript")]
use neo_ultralight::javascript_object::*;

macro_rules! export {
    ($name:path: ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        let _: unsafe extern "C" fn($($arg),*) $(-> $ret)? = $name;
    };
}

#[cfg(feature = "javascript")]
#[test]
fn upstream_jni_exports_have_the_expected_c_signatures() {
    export!(JSStringCreateWithUTF8CString: (*const c_char) -> JSStringRef);
    export!(JSStringCreateWithCharacters: (*const u16, usize) -> JSStringRef);
    export!(JSStringRetain: (JSStringRef) -> JSStringRef);
    export!(JSStringRelease: (JSStringRef));
    export!(JSStringGetLength: (JSStringRef) -> usize);
    export!(JSStringGetCharactersPtr: (JSStringRef) -> *const u16);
    export!(JSStringGetMaximumUTF8CStringSize: (JSStringRef) -> usize);
    export!(JSStringGetUTF8CString: (JSStringRef, *mut c_char, usize) -> usize);
    export!(JSStringIsEqual: (JSStringRef, JSStringRef) -> bool);
    export!(JSStringIsEqualToUTF8CString: (JSStringRef, *const c_char) -> bool);

    export!(JSContextGroupCreate: () -> JSContextGroupRef);
    export!(JSContextGroupRetain: (JSContextGroupRef) -> JSContextGroupRef);
    export!(JSContextGroupRelease: (JSContextGroupRef));
    export!(JSGlobalContextCreate: (JSClassRef) -> JSGlobalContextRef);
    export!(JSGlobalContextCreateInGroup: (JSContextGroupRef, JSClassRef) -> JSGlobalContextRef);
    export!(JSGlobalContextRetain: (JSGlobalContextRef) -> JSGlobalContextRef);
    export!(JSGlobalContextRelease: (JSGlobalContextRef));
    export!(JSGlobalContextCopyName: (JSGlobalContextRef) -> JSStringRef);
    export!(JSGlobalContextSetName: (JSGlobalContextRef, JSStringRef));
    export!(JSContextGetGlobalContext: (JSContextRef) -> JSGlobalContextRef);
    export!(JSContextGetGroup: (JSContextRef) -> JSContextGroupRef);
    export!(JSContextGetGlobalObject: (JSContextRef) -> JSObjectRef);
    export!(JSEvaluateScript: (JSContextRef, JSStringRef, JSObjectRef, JSStringRef, c_int, *mut JSValueRef) -> JSValueRef);
    export!(JSCheckScriptSyntax: (JSContextRef, JSStringRef, JSStringRef, c_int, *mut JSValueRef) -> bool);
    export!(JSGarbageCollect: (JSContextRef));

    export!(JSValueMakeUndefined: (JSContextRef) -> JSValueRef);
    export!(JSValueMakeNull: (JSContextRef) -> JSValueRef);
    export!(JSValueMakeBoolean: (JSContextRef, bool) -> JSValueRef);
    export!(JSValueMakeNumber: (JSContextRef, f64) -> JSValueRef);
    export!(JSValueMakeString: (JSContextRef, JSStringRef) -> JSValueRef);
    export!(JSValueMakeSymbol: (JSContextRef, JSStringRef) -> JSValueRef);
    export!(JSValueMakeFromJSONString: (JSContextRef, JSStringRef) -> JSValueRef);
    export!(JSValueGetType: (JSContextRef, JSValueRef) -> JSType);
    export!(JSValueIsUndefined: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsNull: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsBoolean: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsNumber: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsString: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsSymbol: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsObject: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsArray: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueIsDate: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueToNumber: (JSContextRef, JSValueRef, *mut JSValueRef) -> f64);
    export!(JSValueToBoolean: (JSContextRef, JSValueRef) -> bool);
    export!(JSValueToStringCopy: (JSContextRef, JSValueRef, *mut JSValueRef) -> JSStringRef);
    export!(JSValueToObject: (JSContextRef, JSValueRef, *mut JSValueRef) -> JSObjectRef);
    export!(JSValueIsEqual: (JSContextRef, JSValueRef, JSValueRef, *mut JSValueRef) -> bool);
    export!(JSValueIsStrictEqual: (JSContextRef, JSValueRef, JSValueRef) -> bool);
    export!(JSValueIsInstanceOfConstructor: (JSContextRef, JSValueRef, JSObjectRef, *mut JSValueRef) -> bool);
    export!(JSValueCreateJSONString: (JSContextRef, JSValueRef, c_uint, *mut JSValueRef) -> JSStringRef);
    export!(JSValueProtect: (JSContextRef, JSValueRef));
    export!(JSValueUnprotect: (JSContextRef, JSValueRef));
    export!(JSValueIsObjectOfClass: (JSContextRef, JSValueRef, JSClassRef) -> bool);
    export!(JSValueGetTypedArrayType: (JSContextRef, JSValueRef, *mut JSValueRef) -> JSTypedArrayType);

    export!(JSClassCreate: (*const JSClassDefinition) -> JSClassRef);
    export!(JSClassRetain: (JSClassRef) -> JSClassRef);
    export!(JSClassRelease: (JSClassRef));
    export!(JSPropertyNameAccumulatorAddName: (JSPropertyNameAccumulatorRef, JSStringRef));
    export!(JSObjectMake: (JSContextRef, JSClassRef, *mut c_void) -> JSObjectRef);
    export!(JSObjectMakeConstructor: (JSContextRef, JSClassRef, JSObjectCallAsConstructorCallback) -> JSObjectRef);
    export!(JSObjectMakeArray: (JSContextRef, usize, *const JSValueRef, *mut JSValueRef) -> JSObjectRef);
    export!(JSObjectMakeDate: (JSContextRef, usize, *const JSValueRef, *mut JSValueRef) -> JSObjectRef);
    export!(JSObjectMakeError: (JSContextRef, usize, *const JSValueRef, *mut JSValueRef) -> JSObjectRef);
    export!(JSObjectMakeRegExp: (JSContextRef, usize, *const JSValueRef, *mut JSValueRef) -> JSObjectRef);
    export!(JSObjectMakeFunction: (JSContextRef, JSStringRef, c_uint, *const JSStringRef, JSStringRef, JSStringRef, c_int, *mut JSValueRef) -> JSObjectRef);
    export!(JSObjectMakeFunctionWithCallback: (JSContextRef, JSStringRef, JSObjectCallAsFunctionCallback) -> JSObjectRef);
    export!(JSObjectCallAsFunction: (JSContextRef, JSObjectRef, JSObjectRef, usize, *const JSValueRef, *mut JSValueRef) -> JSValueRef);
    export!(JSObjectCallAsConstructor: (JSContextRef, JSObjectRef, usize, *const JSValueRef, *mut JSValueRef) -> JSObjectRef);
    export!(JSObjectIsFunction: (JSContextRef, JSObjectRef) -> bool);
    export!(JSObjectIsConstructor: (JSContextRef, JSObjectRef) -> bool);
    export!(JSObjectGetProperty: (JSContextRef, JSObjectRef, JSStringRef, *mut JSValueRef) -> JSValueRef);
    export!(JSObjectGetPropertyAtIndex: (JSContextRef, JSObjectRef, c_uint, *mut JSValueRef) -> JSValueRef);
    export!(JSObjectGetPropertyForKey: (JSContextRef, JSObjectRef, JSValueRef, *mut JSValueRef) -> JSValueRef);
    export!(JSObjectHasProperty: (JSContextRef, JSObjectRef, JSStringRef) -> bool);
    export!(JSObjectHasPropertyForKey: (JSContextRef, JSObjectRef, JSValueRef, *mut JSValueRef) -> bool);
    export!(JSObjectSetProperty: (JSContextRef, JSObjectRef, JSStringRef, JSValueRef, JSPropertyAttributes, *mut JSValueRef));
    export!(JSObjectSetPropertyAtIndex: (JSContextRef, JSObjectRef, c_uint, JSValueRef, *mut JSValueRef));
    export!(JSObjectSetPropertyForKey: (JSContextRef, JSObjectRef, JSValueRef, JSValueRef, JSPropertyAttributes, *mut JSValueRef));
    export!(JSObjectDeleteProperty: (JSContextRef, JSObjectRef, JSStringRef, *mut JSValueRef) -> bool);
    export!(JSObjectDeletePropertyForKey: (JSContextRef, JSObjectRef, JSValueRef, *mut JSValueRef) -> bool);
    export!(JSObjectGetPrototype: (JSContextRef, JSObjectRef) -> JSValueRef);
    export!(JSObjectSetPrototype: (JSContextRef, JSObjectRef, JSValueRef));
    export!(JSObjectCopyPropertyNames: (JSContextRef, JSObjectRef) -> JSPropertyNameArrayRef);
    export!(JSPropertyNameArrayGetCount: (JSPropertyNameArrayRef) -> usize);
    export!(JSPropertyNameArrayGetNameAtIndex: (JSPropertyNameArrayRef, usize) -> JSStringRef);
    export!(JSPropertyNameArrayRelease: (JSPropertyNameArrayRef));
    export!(JSObjectSetPrivate: (JSObjectRef, *mut c_void) -> bool);
    export!(JSObjectGetPrivate: (JSObjectRef) -> *mut c_void);
}

#[cfg(feature = "dx12")]
#[test]
fn gpu_exports_have_the_expected_c_signatures() {
    use neo_ultralight::gpu_driver::*;
    use neo_ultralight::types::ULRenderTarget;

    export!(ulApplyProjection: (ULMatrix4x4, f32, f32, bool) -> ULMatrix4x4);
    export!(ulPlatformSetGPUDriver: (ULGPUDriver));
    export!(neoGpuDriverUseWgpu: (*mut *mut c_char) -> bool);
    export!(neoGpuDriverDisableWgpu: ());
    export!(neoGpuDriverRenderView: (usize, u32, u32, *const c_void, usize, usize, *mut *mut c_char) -> ULRenderTarget);
    export!(neoGpuDriverDestroyView: (usize));
}

#[cfg(feature = "gpu_native")]
#[test]
fn native_gpu_exports_have_the_expected_c_signatures() {
    use neo_ultralight::gpu_native::*;
    use neo_ultralight::types::ULView;

    export!(neoGpuGetViewFrame: (ULView, *mut *mut c_char) -> NeoGpuFrame);
    export!(neoGpuDriverDisable: ());
    export!(neoGpuDriverDisableWgpu: ());
    export!(neoGpuFreeError: (*mut c_char));
    assert_eq!(offset_of!(NeoGpuFrame, view_key), 8);
    assert_eq!(
        offset_of!(NeoGpuFrame, texture),
        offset_of!(NeoGpuFrame, synchronization) - 8
    );
    assert_eq!(
        offset_of!(NeoGpuFrame, serial),
        size_of::<NeoGpuFrame>() - 8
    );
    assert_eq!(
        size_of::<NeoGpuFrame>(),
        if size_of::<usize>() == 8 { 80 } else { 72 }
    );
}

#[cfg(feature = "opengl")]
#[test]
fn opengl_exports_have_the_expected_c_signatures() {
    use neo_ultralight::gpu_native::*;
    use neo_ultralight::gpu_opengl::OpenGlConfig;
    use neo_ultralight::types::ULView;

    export!(neoGpuUseOpenGL: (*const OpenGlConfig, *mut *mut c_char) -> bool);
    export!(neoGpuOpenGLReleaseFrame: (ULView, u64, u64, *mut *mut c_char) -> bool);
    assert_eq!(offset_of!(OpenGlConfig, is_current), 3 * size_of::<usize>());
    assert_eq!(size_of::<OpenGlConfig>(), 4 * size_of::<usize>());
}

#[cfg(feature = "vulkan")]
#[test]
fn vulkan_exports_have_the_expected_c_signatures() {
    use neo_ultralight::gpu_native::*;
    use neo_ultralight::gpu_vulkan::VulkanConfig;

    export!(neoGpuUseVulkan: (*const VulkanConfig, *mut *mut c_char) -> bool);
    assert_eq!(
        offset_of!(VulkanConfig, get_instance_proc_addr),
        if size_of::<usize>() == 8 { 48 } else { 24 }
    );
    assert_eq!(
        size_of::<VulkanConfig>(),
        if size_of::<usize>() == 8 { 56 } else { 28 }
    );
}

#[test]
fn public_value_types_match_the_c_headers() {
    use neo_ultralight::types::*;

    assert_eq!(size_of::<ULIntRect>(), 16);
    assert_eq!(size_of::<ULRect>(), 16);
    assert_eq!(size_of::<ULColor>(), 20);
    assert_eq!(offset_of!(ULColor, space), 16);
    assert_eq!(offset_of!(ULColor, flags), 17);
    assert_eq!(UL_COLOR_FLAGS_SET, 1);
    assert_eq!(UL_COLOR_FLAGS_INVALID, 2);
    assert_eq!(size_of::<ULRenderTarget>(), 48);
    assert_eq!(offset_of!(ULRenderTarget, width), 4);
    assert_eq!(offset_of!(ULRenderTarget, texture_format), 24);
    assert_eq!(offset_of!(ULRenderTarget, uv_coords), 28);
    assert_eq!(offset_of!(ULRenderTarget, render_buffer_id), 44);
    assert_eq!(size_of::<ULBitmapFormat>(), size_of::<c_int>());
    assert_eq!(ULBitmapFormat::Bc7Unorm as c_int, 6);
    assert_eq!(ULBitmapFormat::Rgba32f as c_int, 9);
}

#[cfg(feature = "javascript")]
#[test]
fn jni_constants_and_class_layout_match_the_c_abi() {
    assert_eq!(size_of::<JSType>(), size_of::<c_int>());
    assert_eq!(JSType::BigInt as c_int, 7);
    assert_eq!(size_of::<JSTypedArrayType>(), size_of::<c_int>());
    assert_eq!(JSTypedArrayType::ArrayBuffer as c_int, 9);
    assert_eq!(JSTypedArrayType::None as c_int, 10);
    assert_eq!(JSTypedArrayType::BigInt64Array as c_int, 11);
    assert_eq!(JSTypedArrayType::BigUint64Array as c_int, 12);
    assert_eq!(size_of::<JSPropertyAttributes>(), size_of::<c_uint>());
    assert_eq!(JS_PROPERTY_ATTRIBUTE_READ_ONLY, 1 << 1);
    assert_eq!(JS_PROPERTY_ATTRIBUTE_DONT_ENUM, 1 << 2);
    assert_eq!(JS_PROPERTY_ATTRIBUTE_DONT_DELETE, 1 << 3);
    assert_eq!(JS_CLASS_ATTRIBUTE_NO_AUTOMATIC_PROTOTYPE, 1 << 1);

    assert_eq!(offset_of!(JSClassDefinition, version), 0);
    assert_eq!(offset_of!(JSClassDefinition, attributes), 4);
    assert_eq!(offset_of!(JSClassDefinition, className), 8);
    assert_eq!(
        offset_of!(JSClassDefinition, staticValues),
        2 * size_of::<usize>() + 8
    );
    assert_eq!(
        offset_of!(JSClassDefinition, initialize),
        4 * size_of::<usize>() + 8
    );
    assert_eq!(
        offset_of!(JSClassDefinition, convertToType),
        14 * size_of::<usize>() + 8
    );
    assert_eq!(
        offset_of!(JSClassDefinition, privateData),
        15 * size_of::<usize>() + 8
    );
    assert_eq!(size_of::<JSClassDefinition>(), 16 * size_of::<usize>() + 8);
    assert_eq!(align_of::<JSClassDefinition>(), align_of::<usize>());
    assert_eq!(offset_of!(JSStaticValue, getProperty), size_of::<usize>());
    assert_eq!(
        offset_of!(JSStaticValue, setProperty),
        2 * size_of::<usize>()
    );
    assert_eq!(
        offset_of!(JSStaticFunction, callAsFunction),
        size_of::<usize>()
    );
}
