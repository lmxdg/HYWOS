/* HYWOS BearSSL TLS 客户端（1.3.0）
 *
 * BearSSL 0.6 静态链接进内核，证书链使用系统 CA 生成的信任锚。
 * 传输层由 Rust 自研 TCP 提供（hyw_tcp_* 导出）。
 */
#include "bearssl.h"
#include "bearssl_anchors.inc"

extern int hyw_tcp_connect(const unsigned char *ip, unsigned int port);
extern int hyw_tcp_write(const unsigned char *buf, unsigned int len);
extern int hyw_tcp_read(unsigned char *buf, unsigned int len);
extern void hyw_tcp_close(void);

static const uint16_t gSuites[] = {
    BR_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
    BR_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
    BR_TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
    BR_TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
    BR_TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA256,
    BR_TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA256
};

static unsigned char gIoBuf[BR_SSL_BUFSIZE_BIDI];
static unsigned char gRaw[2 * 1024 * 1024];
static char gHost[128];
static char gPath[256];

static int tls_read(void *ctx, unsigned char *buf, size_t len) {
    int n;
    (void)ctx;
    n = hyw_tcp_read(buf, (unsigned int)len);
    return n < 0 ? -1 : n;
}

static int tls_write(void *ctx, const unsigned char *buf, size_t len) {
    int n;
    (void)ctx;
    n = hyw_tcp_write(buf, (unsigned int)len);
    return n == (int)len ? (int)len : -1;
}

static unsigned long long rdtsc64(void) {
    unsigned int lo, hi;
    __asm__ __volatile__("rdtsc" : "=a"(lo), "=d"(hi));
    return ((unsigned long long)hi << 32) | lo;
}

static void fill_random(unsigned char *out, size_t len) {
    unsigned long long x = rdtsc64() ^ 0x9e3779b97f4a7c15ULL;
    size_t i;
    for (i = 0; i < len; i++) {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out[i] = (unsigned char)(x >> 8);
    }
}

static int hyw_prng_seeder(const br_prng_class **ctx) {
    unsigned char seed[32];
    fill_random(seed, sizeof(seed));
    (*ctx)->update(ctx, seed, sizeof(seed));
    return 1;
}

br_prng_seeder br_prng_seeder_system(const char **name) {
    if (name != 0) *name = "HYWOS-TSC";
    return hyw_prng_seeder;
}

static void inject_entropy(br_ssl_engine_context *eng) {
    unsigned char seed[32];
    unsigned int i;
    fill_random(seed, sizeof(seed));
    br_ssl_engine_inject_entropy(eng, seed, sizeof(seed));
    for (i = 0; i < sizeof(seed); i++) {
        seed[i] = 0;
    }
}

static int lowerb(int c) {
    return (c >= 'A' && c <= 'Z') ? c + 32 : c;
}

static int memeq_nocase(const unsigned char *a, const char *b, unsigned int n) {
    unsigned int i;
    for (i = 0; i < n; i++) {
        if (lowerb(a[i]) != lowerb((unsigned char)b[i])) {
            return 0;
        }
    }
    return 1;
}

static int copy_body(const unsigned char *raw, int n, unsigned char *out, int cap,
                      unsigned char *redirect, unsigned int rcap, unsigned int *rlen) {
    int hdr = -1;
    int i;
    int chunked = 0;
    int status = 0;
    int body;
    int total = 0;

    for (i = 0; i + 3 < n; i++) {
        if (raw[i] == '\r' && raw[i + 1] == '\n' && raw[i + 2] == '\r' && raw[i + 3] == '\n') {
            hdr = i + 4;
            break;
        }
    }
    if (hdr < 0) {
        return -1;
    }
    if (n >= 12 && memeq_nocase(raw, "HTTP/", 5)) {
        status = (raw[9] - '0') * 100 + (raw[10] - '0') * 10 + (raw[11] - '0');
    }
    for (i = 0; i < hdr; i++) {
        if (i + 18 < hdr && memeq_nocase(raw + i, "transfer-encoding:", 18)) {
            int j = i + 18;
            while (j < hdr && (raw[j] == ' ' || raw[j] == '\t')) j++;
            if (j + 7 < hdr && memeq_nocase(raw + j, "chunked", 7)) {
                chunked = 1;
            }
        }
    }
    if (status >= 300 && status < 400) {
        int j = -1;
        for (i = 0; i < hdr; i++) {
            if (i + 9 < hdr && memeq_nocase(raw + i, "location:", 9)) {
                j = i + 9;
                break;
            }
        }
        if (j >= 0 && redirect != 0 && rlen != 0) {
            int k = 0;
            while (j < hdr && raw[j] == ' ') j++;
            while (j < n && raw[j] != '\r' && raw[j] != '\n' && k < (int)rcap) {
                redirect[k] = raw[j];
                k++;
                j++;
            }
            *rlen = (unsigned int)k;
        }
        return -2;
    }
    body = hdr;
    if (chunked) {
        while (body < n) {
            int sz = 0;
            int digits = 0;
            while (body < n) {
                int c = raw[body++];
                int d;
                if (c >= '0' && c <= '9') d = c - '0';
                else if (c >= 'a' && c <= 'f') d = c - 'a' + 10;
                else if (c >= 'A' && c <= 'F') d = c - 'A' + 10;
                else break;
                sz = sz * 16 + d;
                digits++;
            }
            while (body < n && raw[body] != '\n') body++;
            if (body < n) body++;
            if (!digits || sz <= 0) break;
            for (i = 0; i < sz && body < n && total < cap; i++) {
                out[total++] = raw[body++];
            }
            while (body < n && raw[body] != '\n') body++;
            if (body < n) body++;
        }
    } else {
        while (body < n && total < cap) {
            out[total++] = raw[body++];
        }
    }
    return total;
}

static void app_str(char *req, int *rl, int cap, const char *s, unsigned int n) {
    unsigned int i = 0;
    while (i < n && *rl < cap - 1) {
        req[(*rl)++] = s[i++];
    }
}
static void app_cstr(char *req, int *rl, int cap, const char *s) {
    while (*s != 0 && *rl < cap - 1) req[(*rl)++] = *s++;
}
static void app_num(char *req, int *rl, int cap, unsigned int v) {
    char b[12];
    int n = 0;
    if (v == 0) { app_str(req, rl, cap, "0", 1); return; }
    while (v > 0 && n < 11) { b[n++] = (char)('0' + v % 10); v /= 10; }
    while (n > 0 && *rl < cap - 1) req[(*rl)++] = b[--n];
}

static int tls_request(const char *host, unsigned int host_len,
                       const unsigned char *ip, unsigned int port,
                       const char *path, unsigned int path_len,
                       const char *method, unsigned int method_len,
                       const char *content_type, unsigned int ct_len,
                       const char *auth, unsigned int auth_len,
                       const unsigned char *body, unsigned int body_len,
                       unsigned char *out, unsigned int out_cap,
                       unsigned int *err, unsigned int days, unsigned int secs,
                       unsigned char *redirect, unsigned int redirect_cap,
                       unsigned int *redirect_len) {
    br_ssl_client_context sc;
    br_x509_minimal_context xc;
    br_sslio_context ioc;
    char req[768];
    int rl = 0;
    int total = 0;
    unsigned int i;

    if (host == 0 || ip == 0 || path == 0 || out == 0 || err == 0) {
        if (err) *err = 1;
        return -1;
    }
    *err = 0;
    if (host_len >= sizeof(gHost) || path_len >= sizeof(gPath)) {
        *err = 1;
        return -1;
    }
    for (i = 0; i < host_len; i++) gHost[i] = host[i];
    gHost[host_len] = 0;
    for (i = 0; i < path_len; i++) gPath[i] = path[i];
    gPath[path_len] = 0;

    if (hyw_tcp_connect(ip, port) <= 0) {
            *err = 2;
        return -1;
    }
    br_ssl_client_init_full(&sc, &xc, TAs, TAs_NUM);
    br_ssl_engine_set_suites(&sc.eng, gSuites, sizeof(gSuites) / sizeof(gSuites[0]));
    br_x509_minimal_set_time(&xc, days, secs);
    inject_entropy(&sc.eng);
    br_ssl_engine_set_buffer(&sc.eng, gIoBuf, sizeof(gIoBuf), 0);
    if (!br_ssl_client_reset(&sc, gHost, 0)) {
        *err = 3 + (unsigned int)br_ssl_engine_last_error(&sc.eng) * 16;
        hyw_tcp_close();
        return -1;
    }
    br_sslio_init(&ioc, &sc.eng, tls_read, 0, tls_write, 0);

    app_str(req, &rl, sizeof(req), method, method_len);
    app_str(req, &rl, sizeof(req), " ", 1);
    app_str(req, &rl, sizeof(req), gPath, path_len);
    app_cstr(req, &rl, sizeof(req), " HTTP/1.1\r\nHost: ");
    app_str(req, &rl, sizeof(req), gHost, host_len);
    app_cstr(req, &rl, sizeof(req), "\r\nUser-Agent: HYWOS/1.3.0\r\nAccept: */*\r\nConnection: close\r\n");
    if (auth != 0 && auth_len > 0) {
        app_cstr(req, &rl, sizeof(req), "Authorization: Bearer ");
        app_str(req, &rl, sizeof(req), auth, auth_len);
        app_cstr(req, &rl, sizeof(req), "\r\n");
    }
    if (body != 0 && body_len > 0) {
        if (content_type != 0 && ct_len > 0) {
            app_cstr(req, &rl, sizeof(req), "Content-Type: ");
            app_str(req, &rl, sizeof(req), content_type, ct_len);
            app_cstr(req, &rl, sizeof(req), "\r\n");
        }
        app_cstr(req, &rl, sizeof(req), "Content-Length: ");
        app_num(req, &rl, sizeof(req), body_len);
        app_cstr(req, &rl, sizeof(req), "\r\n");
    }
    app_cstr(req, &rl, sizeof(req), "\r\n");
    if (body != 0 && body_len > 0) {
        app_str(req, &rl, sizeof(req), (const char *)body, body_len);
    }

    if (br_sslio_write_all(&ioc, req, (size_t)rl) < 0) {
        *err = 4 + (unsigned int)br_ssl_engine_last_error(&sc.eng) * 16;
        hyw_tcp_close();
        return -1;
    }
    if (br_sslio_flush(&ioc) < 0) {
        *err = 5 + (unsigned int)br_ssl_engine_last_error(&sc.eng) * 16;
        hyw_tcp_close();
        return -1;
    }
    while (total < (int)sizeof(gRaw) - 1) {
        int n = br_sslio_read(&ioc, gRaw + total, sizeof(gRaw) - 1 - total);
        if (n <= 0) break;
        total += n;
    }
    hyw_tcp_close();
    if (total <= 0) {
        *err = 5 + (unsigned int)br_ssl_engine_last_error(&sc.eng) * 16;
        return -1;
    }
    if (redirect != 0 && redirect_len != 0) *redirect_len = 0;
    total = copy_body(gRaw, total, out, (int)out_cap, redirect, redirect_cap, redirect_len);
    if (total < 0) {
        *err = 6;
        return -1;
    }
    return total;
}

int hyw_tls_https_get(const char *host, unsigned int host_len,
                      const unsigned char *ip, unsigned int port,
                      const char *path, unsigned int path_len,
                      unsigned char *out, unsigned int out_cap,
                      unsigned int *err, unsigned int days, unsigned int secs,
                      unsigned char *redirect, unsigned int redirect_cap,
                      unsigned int *redirect_len) {
    return tls_request(host, host_len, ip, port, path, path_len,
        "GET", 3, 0, 0, 0, 0, 0, 0, out, out_cap, err, days, secs,
        redirect, redirect_cap, redirect_len);
}

int hyw_tls_https_post(const char *host, unsigned int host_len,
                       const unsigned char *ip, unsigned int port,
                       const char *path, unsigned int path_len,
                       const char *auth, unsigned int auth_len,
                       const unsigned char *body, unsigned int body_len,
                       unsigned char *out, unsigned int out_cap,
                       unsigned int *err, unsigned int days, unsigned int secs) {
    return tls_request(host, host_len, ip, port, path, path_len,
        "POST", 4, "application/json", 16, auth, auth_len, body, body_len,
        out, out_cap, err, days, secs, 0, 0, 0);
}

/* 内核不使用 SSE2/64-bit 专用实现，返回 0 让 BearSSL 选可移植实现。 */
br_chacha20_run br_chacha20_sse2_get(void) { return 0; }
br_poly1305_run br_poly1305_ctmulq_get(void) { return 0; }
