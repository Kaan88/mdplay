// The shim's SDK-free Windows code against the real system: the stored token and the
// authenticated GET. Never part of the DLL; built and run by scripts\test-shim.ps1.
#include <winsock2.h>
#include <ws2tcpip.h>
#include "token_store.h"
#include "winhttp_get.h"
#include <chrono>
#include <cstdio>
#include <functional>
#include <future>
#include <thread>
#pragma comment(lib, "ws2_32.lib")

static int g_failed = 0;
#define CHECK(cond) \
    do { if (!(cond)) { std::printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); ++g_failed; } } while (0)

static void check_token_store() {
    const std::string plain = "OBVIOUSLY-FAKE";
    const auto stored = token_store::protect(plain);
    CHECK(!stored.empty());
    CHECK(stored.find(plain) == std::string::npos);
    CHECK(stored.find("4f4256494f55534c59") == std::string::npos); // the same text as hex
    CHECK(token_store::unprotect(stored) == plain);
    CHECK(token_store::protect("").empty());
    CHECK(token_store::protect(std::string(513, 'x')).empty());
    auto damaged = stored;
    damaged.back() = damaged.back() == '0' ? '1' : '0';
    CHECK(!token_store::unprotect(damaged));
    for (const char* bad : {"", "0", "zz", "00", "OBVIOUSLY-FAKE"}) CHECK(!token_store::unprotect(bad));
}

struct server {
    SOCKET s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    uint16_t port = 0;
    server() {
        sockaddr_in a{};
        a.sin_family = AF_INET;
        a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        int n = sizeof(a);
        CHECK(bind(s, reinterpret_cast<sockaddr*>(&a), n) == 0 && listen(s, 4) == 0);
        getsockname(s, reinterpret_cast<sockaddr*>(&a), &n);
        port = ntohs(a.sin_port);
    }
    ~server() { closesocket(s); }
    // Reads one request up to its blank line. The caller closes the socket.
    SOCKET take(std::string& text) const {
        const SOCKET c = accept(s, nullptr, nullptr);
        char buf[1024];
        while (text.find("\r\n\r\n") == std::string::npos) {
            const int n = recv(c, buf, sizeof(buf), 0);
            if (n <= 0) break;
            text.append(buf, size_t(n));
        }
        return c;
    }
};

static const uint8_t k_secret[] = {'F', 'A', 'K', 'E'};
template<class Guard>
static int32_t get(uint16_t port, int32_t* info, uint8_t* data, int32_t cap, Guard guard) {
    return winhttp_get(L"127.0.0.1", port, false, "mdplay-test", L"/list", k_secret, 4, data, cap, info, guard);
}
static int no_abort(const std::function<void()>&) { return 0; }

static void check_reply_and_redirect() {
    uint8_t data[8]{};
    const auto once = [&](const char* reply, int32_t* info, int32_t cap) {
        server srv;
        std::string text;
        std::thread t([&] {
            const SOCKET c = srv.take(text);
            send(c, reply, static_cast<int>(strlen(reply)), 0);
            shutdown(c, SD_SEND);
            closesocket(c);
        });
        const auto n = get(srv.port, info, data, cap, no_abort);
        t.join();
        CHECK(text.find("Authorization: Token FAKE\r\n") != std::string::npos);
        return n;
    };
    int32_t info[4] = {-1, -1, -1, -1};
    CHECK(once("HTTP/1.1 200 OK\r\nX-RateLimit-Remaining: 7\r\nContent-Length: 2\r\n\r\n[]", info, 8) == 2);
    CHECK(info[0] == 200 && info[1] == 7 && data[0] == '[' && data[1] == ']');
    CHECK(once("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]", info, 1) == -1);
    // The credential must not follow a redirect: the 302 itself comes back.
    CHECK(once("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/other\r\nContent-Length: 0\r\n\r\n", info, 8) == 0);
    CHECK(info[0] == 302);
}

// A server that takes the request and never answers, or stops halfway through the body.
static void check_abort_ends_a_blocked_get(const char* part) {
    server srv;
    std::promise<std::function<void()>> hooked;
    auto cancel = hooked.get_future();
    int32_t info[4]{}, result = 0;
    uint8_t data[64]{};
    std::thread worker([&] {
        result = get(srv.port, info, data, 64, [&](std::function<void()> f) { hooked.set_value(std::move(f)); return 0; });
    });
    std::string text;
    const SOCKET c = srv.take(text);
    if (*part) send(c, part, static_cast<int>(strlen(part)), 0);
    std::this_thread::sleep_for(std::chrono::milliseconds(300));
    const auto t0 = std::chrono::steady_clock::now();
    cancel.get()();
    worker.join();
    // Left alone it waits for the five-second receive timeout.
    CHECK(std::chrono::steady_clock::now() - t0 < std::chrono::seconds(2));
    CHECK(result == -1);
    closesocket(c);
}

int main() {
    WSADATA wsa;
    if (WSAStartup(MAKEWORD(2, 2), &wsa)) return 1;
    check_token_store();
    check_reply_and_redirect();
    check_abort_ends_a_blocked_get("");
    check_abort_ends_a_blocked_get("HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\n[");
    WSACleanup();
    if (g_failed) { std::printf("win_test: %d check(s) failed\n", g_failed); return 1; }
    std::printf("win_test: all checks passed\n");
    return 0;
}
