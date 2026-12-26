// Collect classic-script candidates using the same HTML parser as litehtml.
#include <gumbo.h>
#include <algorithm>
#include <memory>
#include <string>
#include <vector>

extern "C" {
using neo_script_callback = void (*)(void*, const char*, const char*, const char*);

void neo_collect_page_scripts(const char* html, size_t len, neo_script_callback callback, void* user) noexcept
try {
    const auto destroy = [](GumboOutput* parsed) {
        if (parsed) gumbo_destroy_output(&kGumboDefaultOptions, parsed);
    };
    std::unique_ptr<GumboOutput, decltype(destroy)> parsed(
        gumbo_parse_with_options(&kGumboDefaultOptions, html, len), destroy);
    if (!parsed || !parsed->root) return;

    std::vector<const GumboNode*> pending{parsed->root};
    std::vector<const GumboElement*> scripts;
    while (!pending.empty()) {
        const auto* node = pending.back();
        pending.pop_back();
        // Template contents and foreign-namespace script elements are inert.
        if (node->type != GUMBO_NODE_ELEMENT) continue;
        const auto& element = node->v.element;
        if (element.tag_namespace == GUMBO_NAMESPACE_HTML && element.tag == GUMBO_TAG_SCRIPT) {
            scripts.push_back(&element);
            continue;
        }
        if (element.tag == GUMBO_TAG_TEMPLATE || element.tag == GUMBO_TAG_NOSCRIPT) continue;
        for (size_t i = element.children.length; i > 0; --i) {
            pending.push_back(static_cast<const GumboNode*>(element.children.data[i - 1]));
        }
    }
    // HTML tree construction can rearrange nodes. Use source order for execution.
    std::sort(scripts.begin(), scripts.end(), [](const GumboElement* a, const GumboElement* b) {
        return a->start_pos.offset < b->start_pos.offset;
    });
    for (const auto* element : scripts) {
        const auto* src = gumbo_get_attribute(&element->attributes, "src");
        const auto* type = gumbo_get_attribute(&element->attributes, "type");
        std::string text;
        if (!src) {
            for (size_t i = 0; i < element->children.length; ++i) {
                const auto* child = static_cast<const GumboNode*>(element->children.data[i]);
                if (child->type == GUMBO_NODE_TEXT || child->type == GUMBO_NODE_WHITESPACE ||
                    child->type == GUMBO_NODE_CDATA) text += child->v.text.text;
            }
        }
        callback(user, src ? src->value : nullptr, type ? type->value : "", text.c_str());
    }
} catch (...) {
    // Do not unwind C++ exceptions across the Rust FFI boundary.
}
}
