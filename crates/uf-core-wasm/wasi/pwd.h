/* Aucune base d'utilisateurs : le dossier personnel vient de HOME. */
#ifndef UF_WASI_PWD_H
#define UF_WASI_PWD_H
#include <errno.h>
#include <stddef.h>
#include <sys/types.h>

struct passwd { char *pw_name; char *pw_dir; };

static inline int getpwuid_r(uid_t uid, struct passwd *pwd, char *buf, size_t size,
			     struct passwd **result)
{
	(void)uid; (void)pwd; (void)buf; (void)size;
	*result = NULL;
	return ENOSYS;
}
#endif
