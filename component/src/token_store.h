// The ListenBrainz token as the profile keeps it: DPAPI for the current Windows user, as hex.
// SDK-free, so win_test.cpp runs the code host.cpp ships. crypt32 is loaded only when used.
#pragma once
#include <windows.h>
#include <wincrypt.h>
#include <bit>
#include <optional>
#include <string>
#include <string_view>

namespace token_store {
constexpr size_t max_length = 512;

struct crypt {
    HMODULE lib = LoadLibraryExW(L"crypt32.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    ~crypt() { if (lib) FreeLibrary(lib); }
    template<class F> F get(const char* name) const {
        return lib ? std::bit_cast<F>(GetProcAddress(lib, name)) : nullptr;
    }
};

// Owned by DPAPI's LocalAlloc; wiped before it is freed.
struct blob {
    DATA_BLOB b{};
    ~blob() {
        if (!b.pbData) return;
        SecureZeroMemory(b.pbData, b.cbData);
        LocalFree(b.pbData);
    }
};

inline DATA_BLOB view(std::string_view s) {
    return {static_cast<DWORD>(s.size()), reinterpret_cast<BYTE*>(const_cast<char*>(s.data()))};
}
constexpr std::string_view purpose = "mdplay ListenBrainz token";

// Empty on failure. The caller must not store the plain text instead.
inline std::string protect(std::string_view plain) {
    if (plain.empty() || plain.size() > max_length) return {};
    crypt api;
    const auto run = api.get<decltype(&::CryptProtectData)>("CryptProtectData");
    if (!run) return {};
    DATA_BLOB in = view(plain), salt = view(purpose);
    blob out;
    if (!run(&in, nullptr, &salt, nullptr, nullptr, CRYPTPROTECT_UI_FORBIDDEN, &out.b)) return {};
    static const char digits[] = "0123456789abcdef";
    std::string hex;
    hex.reserve(size_t(out.b.cbData) * 2);
    for (DWORD i = 0; i < out.b.cbData; ++i) {
        hex += digits[out.b.pbData[i] >> 4];
        hex += digits[out.b.pbData[i] & 15];
    }
    return hex;
}

// Nothing for damaged text and for another user's or computer's profile.
inline std::optional<std::string> unprotect(std::string_view hex) {
    if (hex.empty() || hex.size() % 2 || hex.size() > 16384) return {};
    const auto digit = [](char c) {
        return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : -1;
    };
    std::string bytes;
    bytes.reserve(hex.size() / 2);
    for (size_t i = 0; i < hex.size(); i += 2) {
        const int high = digit(hex[i]), low = digit(hex[i + 1]);
        if (high < 0 || low < 0) return {};
        bytes += static_cast<char>(high * 16 + low);
    }
    crypt api;
    const auto run = api.get<decltype(&::CryptUnprotectData)>("CryptUnprotectData");
    if (!run) return {};
    DATA_BLOB in = view(bytes), salt = view(purpose);
    blob out;
    if (!run(&in, nullptr, &salt, nullptr, nullptr, CRYPTPROTECT_UI_FORBIDDEN, &out.b)) return {};
    if (!out.b.cbData || out.b.cbData > max_length) return {};
    return std::string(reinterpret_cast<const char*>(out.b.pbData), out.b.cbData);
}
}
