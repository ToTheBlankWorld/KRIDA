const path = require("node:path");
const CopyWebpackPlugin = require("copy-webpack-plugin");
const CssMinimizerPlugin = require("css-minimizer-webpack-plugin");
const HtmlWebpackPlugin = require("html-webpack-plugin");
const MiniCssExtractPlugin = require("mini-css-extract-plugin");
const TerserPlugin = require("terser-webpack-plugin");

/**
 * KRIDA dashboard build and development server.
 *
 * Webpack compiles the React + TypeScript SPA into `dist/`, which the Rust
 * server serves from the same origin as the API in production. The Node.js dev
 * server proxies `/api` and `/healthz` to the local KRIDA server so the browser
 * still sees one origin, exactly as it does behind the Rust server.
 *
 * `secure: false` on the proxy is required because the venue server presents a
 * certificate from its own CA, which a developer's browser does not trust.
 */
const apiTarget = process.env.KRIDA_DEV_SERVER ?? "https://127.0.0.1:8080";

function swcRule() {
  return {
    test: /\.(tsx?|jsx?)$/,
    exclude: /node_modules/,
    use: {
      loader: "swc-loader",
      options: {
        jsc: {
          parser: { syntax: "typescript", tsx: true },
          transform: { react: { runtime: "automatic" } },
          target: "es2022",
        },
      },
    },
  };
}

function fontRule() {
  return {
    test: /\.(woff2?|eot|ttf|otf)$/i,
    type: "asset/resource",
  };
}

module.exports = (_env, argv) => {
  const production = argv.mode === "production";

  return {
    mode: production ? "production" : "development",
    target: ["web", "es2022"],
    entry: { index: "./src/main.tsx" },
    output: {
      path: path.resolve(__dirname, "dist"),
      filename: "assets/[name]-[contenthash].js",
      chunkFilename: "assets/[name]-[contenthash].js",
      assetModuleFilename: "assets/[name]-[contenthash][ext]",
      publicPath: "/",
      clean: true,
    },
    resolve: {
      extensions: [".tsx", ".ts", ".jsx", ".js"],
      alias: {
        "@": path.resolve(__dirname, "src"),
      },
    },
    module: {
      rules: [
        swcRule(),
        {
          test: /\.css$/i,
          use: [
            MiniCssExtractPlugin.loader,
            { loader: "css-loader", options: { importLoaders: 1 } },
            {
              loader: "postcss-loader",
              options: {
                postcssOptions: {
                  plugins: ["@tailwindcss/postcss"],
                },
              },
            },
          ],
        },
        fontRule(),
        {
          test: /\.(png|jpe?g|gif|webp|svg)$/i,
          type: "asset/resource",
        },
      ],
    },
    plugins: [
      new HtmlWebpackPlugin({
        template: path.resolve(__dirname, "index.html"),
        scriptLoading: "defer",
      }),
      new CopyWebpackPlugin({
        patterns: [{ from: path.resolve(__dirname, "public"), to: "." }],
      }),
      new MiniCssExtractPlugin({
        filename: "assets/[name]-[contenthash].css",
      }),
    ],
    optimization: {
      minimizer: [
        new TerserPlugin({
          minify: TerserPlugin.swcMinify,
          terserOptions: {
            compress: { passes: 2 },
            mangle: true,
            format: { comments: false },
          },
        }),
        new CssMinimizerPlugin(),
      ],
      chunkIds: production ? "deterministic" : "named",
      moduleIds: production ? "deterministic" : "named",
    },
    devtool: production ? false : "eval-cheap-module-source-map",
    performance: { hints: false },
    devServer: {
      host: "127.0.0.1",
      port: 3000,
      hot: true,
      historyApiFallback: true,
      proxy: [
        {
          context: ["/api", "/healthz"],
          target: apiTarget,
          secure: false,
          changeOrigin: false,
          ws: true,
        },
      ],
      client: { overlay: true },
    },
  };
};
