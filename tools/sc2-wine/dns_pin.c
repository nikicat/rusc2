// LD_PRELOAD shim: pin specific hostnames to specific IPs at the getaddrinfo
// layer. Wine on Linux always calls glibc for DNS, so this catches every
// Win32 DNS lookup made by wine apps.
//
// Build:
//   cc -shared -fPIC -O2 -o dns_pin.so dns_pin.c -ldl
// Use:
//   LD_PRELOAD=.../dns_pin.so ./wineapp
//
// Pinning is hardcoded below.

#define _GNU_SOURCE
#include <netdb.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <dlfcn.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <sys/socket.h>

static struct pin {
    const char *host;
    const char *ip;  // IPv4 dotted-quad
} pins[] = {
    {"eu.cdn.blizzard.com",   "137.221.64.7"},
    {"us.cdn.blizzard.com",   "137.221.64.7"},
    {"level3.blizzard.com",   "2.16.56.84"},
    {NULL, NULL},
};

static const char *find_pin(const char *host) {
    if (!host) return NULL;
    for (struct pin *p = pins; p->host; p++) {
        if (strcasecmp(host, p->host) == 0) return p->ip;
    }
    return NULL;
}

typedef int (*orig_gai_t)(const char *, const char *, const struct addrinfo *, struct addrinfo **);

int getaddrinfo(const char *node, const char *service,
                const struct addrinfo *hints, struct addrinfo **res) {
    const char *pinned = find_pin(node);
    if (!pinned) {
        static orig_gai_t real_gai = NULL;
        if (!real_gai) real_gai = (orig_gai_t)dlsym(RTLD_NEXT, "getaddrinfo");
        return real_gai(node, service, hints, res);
    }

    // Caller asked for one of our pinned hosts. Build a single-IPv4 result.
    struct addrinfo *ai = calloc(1, sizeof(*ai));
    struct sockaddr_in *sin = calloc(1, sizeof(*sin));
    if (!ai || !sin) { free(ai); free(sin); return EAI_MEMORY; }

    sin->sin_family = AF_INET;
    inet_pton(AF_INET, pinned, &sin->sin_addr);
    if (service) sin->sin_port = htons((unsigned short)atoi(service));

    ai->ai_family = AF_INET;
    ai->ai_socktype = hints ? hints->ai_socktype : SOCK_STREAM;
    ai->ai_protocol = hints ? hints->ai_protocol : 0;
    ai->ai_addrlen = sizeof(*sin);
    ai->ai_addr = (struct sockaddr *)sin;
    ai->ai_canonname = NULL;
    ai->ai_next = NULL;

    *res = ai;
    return 0;
}

// We intentionally do NOT override freeaddrinfo. glibc's freeaddrinfo walks
// the ai_next chain calling free() on ai_addr, ai_canonname, and the node —
// all of which work for our calloc()-allocated structs. Overriding it with
// heuristics ("looks like ours") corrupts the heap when libc-allocated nodes
// happen to match the heuristic.
