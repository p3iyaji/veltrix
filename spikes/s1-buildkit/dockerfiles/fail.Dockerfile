FROM alpine:3.22
RUN echo "step output before failure" && exit 3
