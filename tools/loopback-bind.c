/* LD_PRELOAD for vanilla servers (tools/vanilla-lib.sh): a bind to every interface with a port of its own goes to
 * loopback. Steam's library binds the query port to 0.0.0.0 whatever server.ip says. Port 0 (outgoing) is left alone. */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <dlfcn.h>
#include <netinet/in.h>
#include <string.h>
#include <sys/socket.h>

typedef int (*bind_fn)(int, const struct sockaddr *, socklen_t);

int bind(int fd, const struct sockaddr *addr, socklen_t len) {
  static bind_fn real;
  if (!real) real = (bind_fn)dlsym(RTLD_NEXT, "bind");
  if (addr && addr->sa_family == AF_INET && len >= sizeof(struct sockaddr_in)) {
    struct sockaddr_in a;
    memcpy(&a, addr, sizeof a);
    if (a.sin_port && a.sin_addr.s_addr == htonl(INADDR_ANY)) {
      a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
      return real(fd, (struct sockaddr *)&a, sizeof a);
    }
  } else if (addr && addr->sa_family == AF_INET6 && len >= sizeof(struct sockaddr_in6)) {
    struct sockaddr_in6 a;
    memcpy(&a, addr, sizeof a);
    if (a.sin6_port && IN6_IS_ADDR_UNSPECIFIED(&a.sin6_addr)) {
      /* v4-mapped, so a dual-stack socket still takes 127.0.0.1 */
      int v6only = 0;
      socklen_t n = sizeof v6only;
      getsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &v6only, &n);
      if (v6only) a.sin6_addr = in6addr_loopback;
      else inet_pton(AF_INET6, "::ffff:127.0.0.1", &a.sin6_addr);
      return real(fd, (struct sockaddr *)&a, sizeof a);
    }
  }
  return real(fd, addr, len);
}
