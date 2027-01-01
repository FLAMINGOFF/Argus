FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-remove xvfb xauth libwebkit2gtk-4.1-0 fonts-noto-cjk dbus-daemon dbus-x11 xdg-dbus-proxy python3
USER nobody:nogroup
ENV HOME=/tmp/check LC_ALL=C.UTF-8 GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1
WORKDIR /tmp
