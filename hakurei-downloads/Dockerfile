# The download server with a release in it (ADR-0018). It only copies files, so
# one machine builds it for every platform. The context is hakurei-app/assets,
# and a second one named packs is the folder of the content packs.
ARG SERVER=ghcr.io/shikanime-studio/hakurei/hakurei-downloads-server:latest
ARG PROGRAMS

FROM --platform=linux/amd64 ${PROGRAMS} AS programs

FROM ${SERVER}
COPY --from=programs / /release
COPY content /release/content
COPY --from=packs . /release/content/packs
