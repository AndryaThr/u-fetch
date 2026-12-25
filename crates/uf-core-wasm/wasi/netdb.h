/* Aucune résolution de noms : le réseau de git passe par le `fetch` de la page. */
#ifndef UF_WASI_NETDB_H
#define UF_WASI_NETDB_H
#include <errno.h>
#include <sys/socket.h>

struct addrinfo {
	int ai_flags, ai_family, ai_socktype, ai_protocol;
	socklen_t ai_addrlen;
	struct sockaddr *ai_addr;
	char *ai_canonname;
	struct addrinfo *ai_next;
};
#define EAI_FAIL -4
#ifndef SO_KEEPALIVE
#define SO_KEEPALIVE 9
#endif
#ifndef SO_ERROR
#define SO_ERROR 4
#endif

static inline int getaddrinfo(const char *host, const char *port,
			      const struct addrinfo *hints, struct addrinfo **out)
{
	(void)host; (void)port; (void)hints;
	*out = 0;
	return EAI_FAIL;
}
static inline void freeaddrinfo(struct addrinfo *info) { (void)info; }
static inline const char *gai_strerror(int error) { (void)error; return "no name resolution"; }
static inline int socket(int family, int type, int protocol)
{
	(void)family; (void)type; (void)protocol;
	errno = ENOSYS;
	return -1;
}
static inline int setsockopt(int fd, int level, int name, const void *value, socklen_t size)
{
	(void)fd; (void)level; (void)name; (void)value; (void)size;
	errno = ENOSYS;
	return -1;
}
static inline int connect(int fd, const struct sockaddr *address, socklen_t size)
{
	(void)fd; (void)address; (void)size;
	errno = ENOSYS;
	return -1;
}
#endif
