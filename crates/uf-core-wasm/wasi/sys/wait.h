/* Aucun processus à attendre. */
#ifndef UF_WASI_WAIT_H
#define UF_WASI_WAIT_H
#include <errno.h>
#include <signal.h>
#include <sys/types.h>

#define WIFEXITED(status) 1
#define WEXITSTATUS(status) 127
#define WIFSIGNALED(status) 0
#define WTERMSIG(status) 0

/* Aucun signal non plus. */
#define SIG_BLOCK 0
#define SIG_SETMASK 2
#define sigemptyset(set) ((void)(set), 0)
#define sigaddset(set, number) ((void)(set), 0)
#define sigismember(set, number) ((void)(set), 0)
#define sigpending(set) ((void)(set), 0)
#define sigwait(set, number) ((void)(set), (void)(number), 0)
#define pthread_sigmask(how, set, old) ((void)(set), (void)(old), 0)

static inline pid_t waitpid(pid_t pid, int *status, int options)
{
	(void)pid; (void)status; (void)options;
	errno = ECHILD;
	return -1;
}
#endif
