# The SSH server of Noila's SSH tunnel tests (ADR-0022). Built by crates/test-support/src/ssh.rs, which tags the
# image with a hash of this file and entrypoint.sh, so that a change builds a new image.
FROM alpine:3.25.0
RUN apk add --no-cache openssh-server openssh-keygen socat \
    && adduser -D -s /bin/sh noila \
    && install -d -m 0700 -o noila -g noila /home/noila/.ssh \
    && install -d -m 0700 /noila/keys
COPY --chmod=0755 entrypoint.sh /noila/entrypoint.sh
LABEL noila-test=harness
EXPOSE 22
ENTRYPOINT ["/noila/entrypoint.sh"]
