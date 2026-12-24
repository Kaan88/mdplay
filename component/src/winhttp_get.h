// One authenticated GET over the system's WinHTTP, with redirects, cookies and automatic
// authentication off. SDK-free, so win_test.cpp runs the code host.cpp ships.
#pragma once
#include <windows.h>
#include <winhttp.h>
#include <atomic>
#include <bit>
#include <cstdint>
#include <cstring>
#include <cwchar>
#include <memory>
#include <string>

// `guard` takes the function that ends the request and returns an object that keeps it hooked to
// the caller's abort. Without it a blocked call holds the worker until WinHTTP's own timeouts.
template<class Guard>
int32_t winhttp_get(const wchar_t* host, uint16_t port, bool tls, const char* agent, const wchar_t* path,
    const uint8_t* secret, int32_t length, uint8_t* data, int32_t cap, int32_t* status_rate, Guard guard) {
    if (length <= 0 || length > 512 || cap <= 0) return -1;
    struct module {
        HMODULE h = LoadLibraryExW(L"winhttp.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        ~module() { if (h) FreeLibrary(h); }
    } lib;
    if (!lib.h) return -1;
#define MDP_WINHTTP(name) \
    const auto name = std::bit_cast<decltype(&::WinHttp##name)>(GetProcAddress(lib.h, "WinHttp" #name)); \
    if (!name) return -1
    MDP_WINHTTP(Open);
    MDP_WINHTTP(CloseHandle);
    MDP_WINHTTP(SetTimeouts);
    MDP_WINHTTP(Connect);
    MDP_WINHTTP(OpenRequest);
    MDP_WINHTTP(SetOption);
    MDP_WINHTTP(SendRequest);
    MDP_WINHTTP(ReceiveResponse);
    MDP_WINHTTP(QueryHeaders);
    MDP_WINHTTP(ReadData);
#undef MDP_WINHTTP

    using handle = std::unique_ptr<void, decltype(&::WinHttpCloseHandle)>;
    const std::wstring user_agent(agent, agent + strlen(agent));
    handle session(Open(user_agent.c_str(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0), CloseHandle);
    if (!session || !SetTimeouts(session.get(), 3000, 3000, 3000, 5000)) return -1;
    handle conn(Connect(session.get(), host, port, 0), CloseHandle);
    if (!conn) return -1;
    // Closing the request from another thread ends a call blocked in it. The exchange makes
    // sure it is closed once, by whichever side comes first.
    struct request {
        std::atomic<void*> h;
        decltype(&::WinHttpCloseHandle) close_handle;
        void close() noexcept { if (void* old = h.exchange(nullptr)) close_handle(old); }
        ~request() { close(); }
    } req{OpenRequest(conn.get(), L"GET", path, nullptr, WINHTTP_NO_REFERER,
        WINHTTP_DEFAULT_ACCEPT_TYPES, tls ? WINHTTP_FLAG_SECURE : 0), CloseHandle};
    DWORD policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    DWORD disable = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_REDIRECTS;
    if (!req.h || !SetOption(req.h, WINHTTP_OPTION_REDIRECT_POLICY, &policy, sizeof(policy))
        || !SetOption(req.h, WINHTTP_OPTION_DISABLE_FEATURE, &disable, sizeof(disable))) return -1;
    [[maybe_unused]] auto hook = guard([&req] { req.close(); });
    {
        struct header {
            wchar_t text[560] = L"Authorization: Token ";
            ~header() { SecureZeroMemory(text, sizeof(text)); }
        } auth;
        auto pos = wcslen(auth.text);
        for (int32_t i = 0; i < length; ++i) auth.text[pos++] = secret[i];
        if (!SendRequest(req.h, auth.text, static_cast<DWORD>(pos), nullptr, 0, 0, 0)) return -1;
    }
    if (!ReceiveResponse(req.h, nullptr)) return -1;
    DWORD size = sizeof(DWORD), status = 0;
    if (!QueryHeaders(req.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        nullptr, &status, &size, nullptr)) return -1;
    status_rate[0] = static_cast<int32_t>(status);
    int slot = 1;
    for (auto key : {L"X-RateLimit-Remaining", L"X-RateLimit-Reset-In", L"Retry-After"}) {
        wchar_t value[64]{};
        size = sizeof(value);
        if (QueryHeaders(req.h, WINHTTP_QUERY_CUSTOM, key, value, &size, nullptr)) {
            wchar_t* end = nullptr;
            const long n = wcstol(value, &end, 10);
            if (end != value && n >= 0) status_rate[slot] = static_cast<int32_t>(n);
        }
        ++slot;
    }
    if (status != 200) return 0;
    DWORD used = 0;
    for (;;) {
        DWORD got = 0;
        uint8_t extra = 0;
        const DWORD room = static_cast<DWORD>(cap) - used;
        if (!ReadData(req.h, room ? data + used : &extra, room ? room : 1, &got)) return -1;
        if (got == 0) return static_cast<int32_t>(used);
        if (!room) return -1;
        used += got;
    }
}
