/* Ce que WASI n'a pas et que libgit2 appelle : inclus en tête de chaque fichier C.
 * Un seul utilisateur, aucun processus, aucune prise réseau. */
/* Tout le C du cœur passe ici, mais seul libgit2 définit cette macro (son build.rs). */
#if defined(GIT_REGEX_BUILTIN) && !defined(UF_WASI_SHIM_H)
#define UF_WASI_SHIM_H
#include <errno.h>
#include <sys/types.h>
#include <unistd.h>

#define getpid() 1
static inline uid_t getuid(void) { return 0; }
static inline uid_t geteuid(void) { return 0; }
static inline gid_t getgid(void) { return 0; }
static inline pid_t getppid(void) { return 1; }
static inline pid_t getpgid(pid_t pid) { (void)pid; return 1; }
static inline pid_t getsid(pid_t pid) { (void)pid; return 1; }
static inline pid_t fork(void) { errno = ENOSYS; return -1; }
static inline int execve(const char *path, char *const args[], char *const env[])
{
	(void)path; (void)args; (void)env;
	errno = ENOSYS;
	return -1;
}
#endif
