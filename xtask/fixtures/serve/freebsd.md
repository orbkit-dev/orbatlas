SCETINYTAKESPATH(2) - System Calls Manual

# NAME

**sceTinyTakesPath** - a synthetic function of the fixtures' test module

# LIBRARY

Standard C&#160;Library (libc, &#45;lc)

# SYNOPSIS

*int*  
**sceTinyTakesPath**(*const char \*path*);

# DESCRIPTION

The
**sceTinyTakesPath**()
function of the synthetic test module reads the first byte of
*path*.

# RETURN VALUES

It returns that byte plus five.

Darwin 27.0.0 - September 28, 2026
