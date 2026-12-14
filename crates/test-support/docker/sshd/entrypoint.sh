#!/bin/sh
# Starts the test SSH server: new host keys, the test user's password, an echo service and sshd (ADR-0022).
# NOILA_SSH_PASSWORD and NOILA_SSH_MARK come from the harness; the mark ends the server's version line, so that
# the harness can prove which container a port reaches. NOILA_SSH_PERMIT_OPEN lists the database servers of the
# harness that tunnels may reach (TestSshServer::start_forwarding_to), separated by spaces; it may be empty.
set -eu
ssh-keygen -A
printf 'noila:%s\n' "$NOILA_SSH_PASSWORD" | chpasswd
# Echoes what it receives. Only on the container's own loopback, so it is reachable only through a tunnel.
socat TCP-LISTEN:7,bind=127.0.0.1,fork,reuseaddr EXEC:cat &
# Forwarding is allowed only to the echo service, to port 8, where nothing listens, and to the harness's database
# servers. PermitOpen refuses every other target, which tests the refusal.
exec /usr/sbin/sshd -D -e \
    -o "VersionAddendum=$NOILA_SSH_MARK" \
    -o PasswordAuthentication=yes \
    -o KbdInteractiveAuthentication=no \
    -o PubkeyAuthentication=yes \
    -o PermitRootLogin=no \
    -o AllowTcpForwarding=local \
    -o "PermitOpen=127.0.0.1:7 127.0.0.1:8${NOILA_SSH_PERMIT_OPEN:+ $NOILA_SSH_PERMIT_OPEN}" \
    -o MaxAuthTries=10 \
    -o ClientAliveInterval=0
