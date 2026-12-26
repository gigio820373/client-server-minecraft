import { Config } from "@remotion/cli/config";

// JPEG frames are much faster to capture than PNG and look the same once encoded.
Config.setVideoImageFormat("jpeg");
Config.setJpegQuality(92);
Config.setCodec("h264");
Config.setCrf(18);
Config.setPixelFormat("yuv420p");
Config.setOverwriteOutput(true);
